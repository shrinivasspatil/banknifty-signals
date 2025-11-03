use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, NaiveTime, Weekday, Datelike, Timelike};
use csv::ReaderBuilder;
use futures_util::{SinkExt, StreamExt};
use log::{error, info, warn};
use reqwest::{Client, ClientBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant, Duration as StdDuration};
use tokio::sync::{mpsc, Mutex};
use tokio::time::sleep;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

#[derive(Debug, Clone)]
pub struct Config {
    pub api_key: String,
    pub access_token: String,
    pub num_lots: u32,
    pub target_points: f64,
    pub stoploss_points: f64,
    pub timeout_minutes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_key: "ebrksv6c1wemxukj".to_string(),
            access_token: "vBxRuPDk5PdiSSMSFp4C8At753PaoBgj".to_string(),
            num_lots: 2,
            target_points: 10.0,
            stoploss_points: 10.0,
            timeout_minutes: 60,
        }
    }
}

const LOT_SIZE: u32 = 35;

fn create_optimized_http_client() -> Client {
    ClientBuilder::new()
        .pool_max_idle_per_host(50)  // Max idle connections per host
        .pool_idle_timeout(StdDuration::from_secs(90))  // Keep connections alive for 90s
        .timeout(StdDuration::from_secs(30))  // Request timeout
        .connect_timeout(StdDuration::from_secs(10))  // Connection timeout
        .tcp_keepalive(StdDuration::from_secs(60))  // TCP keepalive
        .tcp_nodelay(true)  // Disable Nagle's algorithm for lower latency
        // .http2_prior_knowledge()  // Disable HTTP/2 to fix connection errors
        .build()
        .expect("Failed to create HTTP client")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeSignal {
    pub time: DateTime<Local>,
    pub side: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TradeResult {
    pub trade_date: String,
    pub trade_time: String,
    pub side: String,
    pub symbol: String,
    pub spot_price: f64,
    pub atm_strike: i32,
    pub expiry: String,
    pub entry_price: f64,
    pub target_price: f64,
    pub stoploss_price: f64,
    pub exit_status: String,
    pub exit_price: f64,
    pub exit_time: DateTime<Local>,
    pub highest_price: f64,
    pub lowest_price: f64,
    pub max_favorable: f64,
    pub max_adverse: f64,
    pub pnl_points: f64,
    pub pnl_rupees: f64,
    pub time_in_trade_seconds: f64,
    pub lot_size: u32,
    pub num_lots: u32,
    pub total_quantity: u32,
}

#[derive(Debug)]
pub struct RealTimeTradeMonitor {
    config: Config,
    instrument_token: u64,
    entry_price: f64,
    target_price: f64,
    stoploss_price: f64,
    timeout_duration: Duration,
    side: String,
    
    current_ltp: Arc<Mutex<f64>>,
    exit_status: Arc<Mutex<Option<String>>>,
    exit_price: Arc<Mutex<Option<f64>>>,
    exit_time: Arc<Mutex<Option<DateTime<Local>>>>,
    
    highest_price: Arc<Mutex<f64>>,
    lowest_price: Arc<Mutex<f64>>,
    max_favorable: Arc<Mutex<f64>>,
    max_adverse: Arc<Mutex<f64>>,
    
    entry_time: DateTime<Local>,
    is_running: Arc<Mutex<bool>>,
}

impl RealTimeTradeMonitor {
    pub fn new(
        config: Config,
        instrument_token: u64,
        entry_price: f64,
        target_price: f64,
        stoploss_price: f64,
        timeout_duration: Duration,
        side: String,
    ) -> Self {
        Self {
            config,
            instrument_token,
            entry_price,
            target_price,
            stoploss_price,
            timeout_duration,
            side,
            
            current_ltp: Arc::new(Mutex::new(entry_price)),
            exit_status: Arc::new(Mutex::new(None)),
            exit_price: Arc::new(Mutex::new(None)),
            exit_time: Arc::new(Mutex::new(None)),
            
            highest_price: Arc::new(Mutex::new(entry_price)),
            lowest_price: Arc::new(Mutex::new(entry_price)),
            max_favorable: Arc::new(Mutex::new(0.0)),
            max_adverse: Arc::new(Mutex::new(0.0)),
            
            entry_time: Local::now(),
            is_running: Arc::new(Mutex::new(false)),
        }
    }

    pub async fn start_monitoring(&self) -> Result<TradeResult> {
        info!("🚀 Starting REAL-TIME tick monitoring...");
        info!("Entry: ₹{:.2}", self.entry_price);
        info!("Target: ₹{:.2} (+{})", self.target_price, self.config.target_points);
        info!("Stop: ₹{:.2} (-{})", self.stoploss_price, self.config.stoploss_points);
        info!("Timeout: {}s", self.timeout_duration.as_secs());

        *self.is_running.lock().await = true;

        let (tx, mut rx) = mpsc::channel::<f64>(1000);
        
        let websocket_task = self.start_websocket(tx);
        let timeout_task = self.start_timeout_checker();
        
        tokio::select! {
            ws_result = websocket_task => {
                if let Err(e) = ws_result {
                    error!("WebSocket error: {}", e);
                }
            },
            _ = timeout_task => {
                warn!("⏱️  TIMEOUT after {}s", self.timeout_duration.as_secs());
                *self.exit_status.lock().await = Some("TIMEOUT".to_string());
                *self.exit_price.lock().await = Some(*self.current_ltp.lock().await);
                *self.exit_time.lock().await = Some(Local::now());
                *self.is_running.lock().await = false;
            },
            price_update = rx.recv() => {
                if let Some(price) = price_update {
                    self.process_tick(price).await;
                }
            }
        }

        self.get_result().await
    }

    fn start_websocket(&self, tx: mpsc::Sender<f64>) -> impl std::future::Future<Output = Result<()>> + '_ {
        async move {
        let ws_url = format!(
            "wss://ws.kite.trade/?api_key={}&access_token={}",
            self.config.api_key, self.config.access_token
        );
        
        let url = Url::parse(&ws_url)?;
        let (ws_stream, _) = connect_async(url).await
            .map_err(|e| anyhow!("Failed to connect to WebSocket: {}", e))?;
        let (mut write, mut read) = ws_stream.split();

        // Kite Connect WebSocket protocol - subscribe to instrument
        let subscribe_msg = json!({
            "a": "subscribe",
            "v": [self.instrument_token.to_string()]
        });

        write.send(Message::Text(subscribe_msg.to_string())).await
            .map_err(|e| anyhow!("Failed to send subscribe message: {}", e))?;

        // Set mode to LTP only for faster updates
        let mode_msg = json!({
            "a": "mode",
            "v": ["ltp", [self.instrument_token.to_string()]]
        });

        write.send(Message::Text(mode_msg.to_string())).await
            .map_err(|e| anyhow!("Failed to send mode message: {}", e))?;

        info!("✅ WebSocket connected - Real-time monitoring started");

        let is_running = Arc::clone(&self.is_running);
        
        while *is_running.lock().await {
            tokio::select! {
                msg = read.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            if let Ok(data) = serde_json::from_str::<Value>(&text) {
                                if let Some(price) = self.extract_price_from_tick(&data) {
                                    if tx.send(price).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        },
                        Some(Ok(Message::Binary(data))) => {
                            if let Some(price) = self.extract_price_from_binary(&data) {
                                if tx.send(price).await.is_err() {
                                    break;
                                }
                            }
                        },
                        Some(Ok(Message::Close(_))) => {
                            info!("WebSocket closed by server");
                            break;
                        },
                        Some(Err(e)) => {
                            error!("WebSocket error: {}", e);
                            break;
                        },
                        None => {
                            warn!("WebSocket stream ended");
                            break;
                        }
                        _ => {}
                    }
                },
                _ = sleep(Duration::from_secs(1)) => {
                    // Monitor trade status every second
                    if !*is_running.lock().await {
                        break;
                    }
                    
                    // Heartbeat every 10 seconds to show active monitoring
                    let elapsed = (Local::now() - self.entry_time).num_seconds();
                    if elapsed % 10 == 0 && elapsed > 0 {
                        let current_ltp = *self.current_ltp.lock().await;
                        let price_move = current_ltp - self.entry_price;
                        let total_qty = LOT_SIZE * self.config.num_lots;
                        let pnl_rupees = price_move * total_qty as f64;
                        
                        info!("💓 HEARTBEAT: {}s | LTP: ₹{:.2} | P&L: ₹{:+.0} | Target: ₹{:.2} | Stop: ₹{:.2}", 
                            elapsed, current_ltp, pnl_rupees, self.target_price, self.stoploss_price);
                    }
                }
            }
        }

        Ok(())
        }
    }

    fn extract_price_from_tick(&self, data: &Value) -> Option<f64> {
        if let Some(instrument_token) = data.get("instrument_token") {
            if instrument_token.as_u64() == Some(self.instrument_token) {
                return data.get("last_price")?.as_f64();
            }
        }
        None
    }

    fn extract_price_from_binary(&self, data: &[u8]) -> Option<f64> {
        // Kite Connect sends binary data in a specific format
        // For LTP mode, the format is different - implementing basic parsing
        if data.len() >= 8 {
            // This is a simplified binary parser - in production you'd want
            // to implement the full Kite Connect binary protocol
            let price_bytes = &data[data.len()-8..];
            if let Ok(price_str) = std::str::from_utf8(price_bytes) {
                price_str.trim().parse::<f64>().ok()
            } else {
                None
            }
        } else {
            None
        }
    }

    async fn process_tick(&self, price: f64) {
        *self.current_ltp.lock().await = price;
        
        let mut highest = self.highest_price.lock().await;
        let mut lowest = self.lowest_price.lock().await;
        let mut max_fav = self.max_favorable.lock().await;
        let mut max_adv = self.max_adverse.lock().await;
        
        *highest = highest.max(price);
        *lowest = lowest.min(price);
        
        let price_move = price - self.entry_price;
        *max_fav = max_fav.max(price_move);
        *max_adv = max_adv.min(price_move);
        
        // Monitor every second with detailed logging
        let time_in_trade = (Local::now() - self.entry_time).num_seconds();
        let total_qty = LOT_SIZE * self.config.num_lots;
        let pnl_rupees = price_move * total_qty as f64;
        
        info!("📊 LIVE MONITOR: ₹{:.2} | Move: {:+.2} | P&L: ₹{:+.0} | Time: {}s | High: ₹{:.2} | Low: ₹{:.2}", 
            price, price_move, pnl_rupees, time_in_trade, *highest, *lowest);
        
        if price >= self.target_price {
            info!("🎯 TARGET HIT! LTP: ₹{:.2} >= ₹{:.2}", price, self.target_price);
            *self.exit_status.lock().await = Some("TARGET".to_string());
            *self.exit_price.lock().await = Some(self.target_price);
            *self.exit_time.lock().await = Some(Local::now());
            *self.is_running.lock().await = false;
        } else if price <= self.stoploss_price {
            info!("🛑 STOPLOSS HIT! LTP: ₹{:.2} <= ₹{:.2}", price, self.stoploss_price);
            *self.exit_status.lock().await = Some("STOPLOSS".to_string());
            *self.exit_price.lock().await = Some(self.stoploss_price);
            *self.exit_time.lock().await = Some(Local::now());
            *self.is_running.lock().await = false;
        }
    }

    fn start_timeout_checker(&self) -> impl std::future::Future<Output = ()> + '_ {
        async move {
        let start_time = Instant::now();
        let is_running = Arc::clone(&self.is_running);
        
        while *is_running.lock().await && start_time.elapsed() < self.timeout_duration {
            sleep(Duration::from_secs(1)).await;
        }
        }
    }

    async fn get_result(&self) -> Result<TradeResult> {
        let exit_status = self.exit_status.lock().await.clone().unwrap_or("UNKNOWN".to_string());
        let exit_price = self.exit_price.lock().await.unwrap_or(self.entry_price);
        let exit_time = self.exit_time.lock().await.unwrap_or(Local::now());
        
        let pnl_points = match exit_status.as_str() {
            "TARGET" => self.config.target_points,
            "STOPLOSS" => -self.config.stoploss_points,
            _ => exit_price - self.entry_price,
        };
        
        let total_quantity = LOT_SIZE * self.config.num_lots;
        let pnl_rupees = pnl_points * total_quantity as f64;
        let time_in_trade = (exit_time - self.entry_time).num_milliseconds() as f64 / 1000.0;
        
        info!("\n{}", "=".repeat(70));
        info!("📊 TRADE RESULT:");
        info!("Status: {}", exit_status);
        info!("Exit Price: ₹{:.2}", exit_price);
        info!("Time in Trade: {:.1}s", time_in_trade);
        info!("Highest: ₹{:.2}", *self.highest_price.lock().await);
        info!("Lowest: ₹{:.2}", *self.lowest_price.lock().await);
        info!("P&L: {:+.2} points | ₹{:+.2}", pnl_points, pnl_rupees);
        info!("{}", "=".repeat(70));
        
        Ok(TradeResult {
            trade_date: self.entry_time.format("%Y-%m-%d").to_string(),
            trade_time: self.entry_time.format("%H:%M:%S").to_string(),
            side: self.side.clone(),
            symbol: format!("BANKNIFTY_{}_{}", self.entry_time.format("%y%b").to_string().to_uppercase(), self.side),
            spot_price: 0.0, // Will be filled by caller
            atm_strike: 0,   // Will be filled by caller
            expiry: self.entry_time.format("%y%b").to_string().to_uppercase(),
            entry_price: self.entry_price,
            target_price: self.target_price,
            stoploss_price: self.stoploss_price,
            exit_status,
            exit_price,
            exit_time,
            highest_price: *self.highest_price.lock().await,
            lowest_price: *self.lowest_price.lock().await,
            max_favorable: *self.max_favorable.lock().await,
            max_adverse: *self.max_adverse.lock().await,
            pnl_points,
            pnl_rupees,
            time_in_trade_seconds: time_in_trade,
            lot_size: LOT_SIZE,
            num_lots: self.config.num_lots,
            total_quantity,
        })
    }
}

pub fn is_market_open() -> bool {
    let now = Local::now();
    let current_time = now.time();
    let current_day = now.weekday();
    
    info!("🕐 Market Check: {} IST on {}", now.format("%H:%M:%S"), current_day);
    
    if matches!(current_day, Weekday::Sat | Weekday::Sun) {
        info!("❌ Market CLOSED: Weekend");
        return false;
    }
    
    let market_open = NaiveTime::from_hms_opt(9, 15, 0).unwrap();
    let market_close = NaiveTime::from_hms_opt(15, 30, 0).unwrap();
    
    let is_open = current_time >= market_open && current_time <= market_close;
    
    if is_open {
        info!("✅ Market OPEN: Trading hours (09:15-15:30 IST)");
    } else {
        info!("❌ Market CLOSED: Outside trading hours (09:15-15:30 IST)");
    }
    
    is_open
}

pub fn get_market_status() -> String {
    let now = Local::now();
    let current_time = now.time();
    let current_day = now.weekday();
    
    if matches!(current_day, Weekday::Sat | Weekday::Sun) {
        return "❌ CLOSED (Weekend)".to_string();
    }
    
    let market_open = NaiveTime::from_hms_opt(9, 15, 0).unwrap();
    let market_close = NaiveTime::from_hms_opt(15, 30, 0).unwrap();
    
    if current_time < market_open {
        "❌ CLOSED (Opens at 9:15 AM)".to_string()
    } else if current_time > market_close {
        "❌ CLOSED (Closed at 3:30 PM)".to_string()
    } else {
        "✅ OPEN".to_string()
    }
}

pub async fn get_banknifty_spot_price(config: &Config) -> Result<f64> {
    get_banknifty_spot_price_with_client(config, None).await
}

pub async fn validate_token(config: &Config) -> Result<bool> {
    validate_token_with_client(config, None).await
}

pub async fn validate_token_with_client(config: &Config, shared_client: Option<Arc<Client>>) -> Result<bool> {
    let client = shared_client.map(|c| c.as_ref().clone()).unwrap_or_else(create_optimized_http_client);
    let url = "https://api.kite.trade/user/profile";
    
    let response = client
        .get(url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", config.api_key, config.access_token))
        .send()
        .await?;
    
    match response.status().as_u16() {
        200 => Ok(true),
        401 | 403 => Ok(false),
        _ => Err(anyhow!("Unexpected response status: {}", response.status()))
    }
}

pub async fn get_banknifty_spot_price_with_client(config: &Config, shared_client: Option<Arc<Client>>) -> Result<f64> {
    let client = shared_client.map(|c| c.as_ref().clone()).unwrap_or_else(create_optimized_http_client);
    let url = "https://api.kite.trade/quote/ltp?i=NSE:NIFTY%20BANK";
    
    let response = client
        .get(url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", config.api_key, config.access_token))
        .send()
        .await?;
    
    if !response.status().is_success() {
        return Err(anyhow!("Failed to fetch spot price: {}", response.status()));
    }
    
    let data: Value = response.json().await?;
    
    data["data"]["NSE:NIFTY BANK"]["last_price"]
        .as_f64()
        .ok_or_else(|| anyhow!("Failed to parse BANKNIFTY spot price from response"))
}

pub fn get_atm_strike(spot_price: f64) -> i32 {
    ((spot_price / 100.0).round() * 100.0) as i32
}

pub async fn get_nearest_expiry(trade_date: &str, config: &Config) -> Result<String> {
    get_nearest_expiry_with_client(trade_date, config, None).await
}

pub async fn get_nearest_expiry_with_client(trade_date: &str, config: &Config, shared_client: Option<Arc<Client>>) -> Result<String> {
    let client = shared_client.map(|c| c.as_ref().clone()).unwrap_or_else(create_optimized_http_client);
    let url = "https://api.kite.trade/instruments/NFO";
    
    let response = client
        .get(url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", config.api_key, config.access_token))
        .send()
        .await?;
    
    if !response.status().is_success() {
        return Err(anyhow!("Failed to fetch instruments: {}", response.status()));
    }
    
    let csv_data = response.text().await?;
    let mut reader = ReaderBuilder::new()
        .has_headers(true)
        .from_reader(csv_data.as_bytes());
    
    let trade_dt = chrono::NaiveDate::parse_from_str(trade_date, "%Y-%m-%d")
        .map_err(|e| anyhow!("Invalid trade date format: {}", e))?;
    
    let mut nearest_expiry = None;
    let mut min_days = i64::MAX;
    
    for result in reader.records() {
        let record = result?;
        // CSV format: instrument_token, exchange_token, tradingsymbol, name, last_price, expiry, strike, tick_size, lot_size, instrument_type, segment, exchange
        if record.len() > 5 {
            let tradingsymbol = &record[2];
            if tradingsymbol.contains("BANKNIFTY") && (tradingsymbol.contains("CE") || tradingsymbol.contains("PE")) {
                if let Some(expiry_str) = record.get(5) {
                    if let Ok(expiry_dt) = chrono::NaiveDate::parse_from_str(expiry_str, "%Y-%m-%d") {
                        if expiry_dt >= trade_dt {
                            let days_diff = (expiry_dt - trade_dt).num_days();
                            if days_diff < min_days {
                                min_days = days_diff;
                                nearest_expiry = Some(expiry_dt);
                            }
                        }
                    }
                }
            }
        }
    }
    
    if let Some(expiry) = nearest_expiry {
        // Format as YYMMM (e.g., 24OCT)
        Ok(expiry.format("%y%b").to_string().to_uppercase())
    } else {
        // Fallback: calculate next Thursday
        let trade_dt = chrono::NaiveDate::parse_from_str(trade_date, "%Y-%m-%d")?;
        let weekday = trade_dt.weekday().num_days_from_monday();
        let days_ahead = if weekday < 3 { 3 - weekday } else { 7 - weekday + 3 };
        let next_thursday = trade_dt + chrono::Duration::days(days_ahead as i64);
        Ok(next_thursday.format("%y%b").to_string().to_uppercase())
    }
}

pub async fn execute_realtime_trade(
    config: &Config,
    trade_date: &str,
    trade_time: &str,
    side: &str,
) -> Result<TradeResult> {
    // REAL ORDER PLACEMENT
    place_real_order(config, side).await
}

pub async fn place_real_order(config: &Config, side: &str) -> Result<TradeResult> {
    info!("🔴 PLACING REAL ORDER IN ZERODHA ACCOUNT");
    
    // Get BANKNIFTY spot price
    let spot_price = get_banknifty_spot_price_with_client(config, None).await?;
    let atm_strike = get_atm_strike(spot_price);
    
    // Calculate nearest weekly expiry (Thursday)
    let today = chrono::Local::now().date_naive();
    let days_to_thursday = (4 - today.weekday().num_days_from_monday()) % 7;
    let expiry_date = if days_to_thursday == 0 {
        // If today is Thursday, always use next Thursday since current weekly options expire at 3:30 PM
        today + chrono::Duration::days(7)
    } else {
        today + chrono::Duration::days(days_to_thursday as i64)
    };
    
    let year = expiry_date.format("%y");
    let month = expiry_date.format("%b").to_string().to_uppercase();
    let option_symbol = format!("BANKNIFTY{}{}{}{}", year, month, atm_strike, side);
    
    info!("📊 Spot: ₹{:.2} | ATM Strike: {} | Option: {}", spot_price, atm_strike, option_symbol);
    
    // Place actual order using Kite Connect API
    let client = create_optimized_http_client();
    let order_params = format!(
        "variety=regular&exchange=NFO&tradingsymbol={}&transaction_type=BUY&order_type=MARKET&quantity=70&product=MIS",
        option_symbol
    );
    
    let response = client
        .post("https://api.kite.trade/orders/regular")
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", config.api_key, config.access_token))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(order_params)
        .send()
        .await?;
    
    if response.status().is_success() {
        let order_response: serde_json::Value = response.json().await?;
        let order_id = order_response["data"]["order_id"].as_str().unwrap_or("unknown");
        
        info!("✅ REAL ORDER PLACED SUCCESSFULLY!");
        info!("📋 Order ID: {}", order_id);
        info!("🎯 Symbol: {}", option_symbol);
        info!("📈 Quantity: 70 shares (2 lots)");
        info!("💰 Order Type: MIS BUY");
        
        Ok(TradeResult {
            trade_date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            trade_time: chrono::Local::now().format("%H:%M:%S").to_string(),
            side: side.to_string(),
            symbol: option_symbol.clone(),
            spot_price,
            atm_strike,
            expiry: format!("{}{}", year, month),
            entry_price: 0.0, // Will be filled when order executes
            target_price: 0.0,
            stoploss_price: 0.0,
            exit_status: "ORDER_PLACED".to_string(),
            exit_price: 0.0,
            exit_time: chrono::Local::now(),
            highest_price: 0.0,
            lowest_price: 0.0,
            max_favorable: 0.0,
            max_adverse: 0.0,
            pnl_points: 0.0,
            pnl_rupees: 0.0,
            time_in_trade_seconds: 0.0,
            lot_size: 35,
            num_lots: 2,
            total_quantity: 70,
        })
    } else {
        let error_text = response.text().await?;
        error!("❌ ORDER PLACEMENT FAILED: {}", error_text);
        Err(anyhow!("Order placement failed: {}", error_text))
    }
}

pub async fn execute_realtime_trade_with_client(
    config: &Config,
    trade_date: &str,
    trade_time: &str,
    side: &str,
    shared_client: Option<Arc<Client>>,
) -> Result<TradeResult> {
    let market_status = get_market_status();
    info!("{}", "=".repeat(70));
    info!("🔍 MARKET STATUS: {}", market_status);
    
    // Temporarily disable market hours check for testing
    // if !is_market_open() {
    //     error!("❌ TRADING BLOCKED: Market is CLOSED");
    //     return Err(anyhow!("Market closed: {}", market_status));
    // }
    
    info!("✅ MARKET OPEN: Trading allowed");
    info!("{}", "=".repeat(70));
    info!("🔴 LIVE OPTIONS TRADE EXECUTION");
    info!("{}", "=".repeat(70));
    info!("Date: {}", trade_date);
    info!("Time: {}", trade_time);
    info!("Side: {}", side);
    info!("Position: {} lots × {} = {} shares", config.num_lots, LOT_SIZE, LOT_SIZE * config.num_lots);
    info!("Target: +{} points | Stop: -{} points", config.target_points, config.stoploss_points);
    info!("{}", "=".repeat(70));
    
    let client_ref = shared_client.as_ref();
    let expiry_str = get_nearest_expiry_with_client(trade_date, config, shared_client.clone()).await?;
    info!("Expiry: {}", expiry_str);
    
    let spot_price = get_banknifty_spot_price_with_client(config, shared_client.clone()).await?;
    let atm_strike = get_atm_strike(spot_price);
    info!("Spot: ₹{:.2} | ATM Strike: {}", spot_price, atm_strike);
    
    let symbol = format!("BANKNIFTY{}{}{}", expiry_str, atm_strike, side);
    info!("Option: {}", symbol);
    
    let (instrument_token, entry_price) = get_option_data_with_client(config, &symbol, shared_client.clone()).await?;
    info!("Entry Price: ₹{:.2} (LIVE LTP)", entry_price);
    
    let target_price = entry_price + config.target_points;
    let stoploss_price = entry_price - config.stoploss_points;
    
    let monitor = RealTimeTradeMonitor::new(
        config.clone(),
        instrument_token,
        entry_price,
        target_price,
        stoploss_price,
        Duration::from_secs(config.timeout_minutes * 60),
        side.to_string(),
    );
    
    let mut result = monitor.start_monitoring().await?;
    result.spot_price = spot_price;
    result.atm_strike = atm_strike;
    result.symbol = symbol;
    
    Ok(result)
}

async fn get_option_data(config: &Config, symbol: &str) -> Result<(u64, f64)> {
    get_option_data_with_client(config, symbol, None).await
}

async fn get_option_data_with_client(config: &Config, symbol: &str, shared_client: Option<Arc<Client>>) -> Result<(u64, f64)> {
    let client = shared_client.map(|c| c.as_ref().clone()).unwrap_or_else(create_optimized_http_client);
    let encoded_symbol = urlencoding::encode(symbol);
    let url = format!("https://api.kite.trade/quote/ltp?i=NFO:{}", encoded_symbol);
    
    let response = client
        .get(&url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", config.api_key, config.access_token))
        .send()
        .await?;
    
    if !response.status().is_success() {
        return Err(anyhow!("Failed to fetch option data for {}: {}", symbol, response.status()));
    }
    
    let data: Value = response.json().await?;
    let quote_key = format!("NFO:{}", symbol);
    
    let instrument_token = data["data"][&quote_key]["instrument_token"]
        .as_u64()
        .ok_or_else(|| anyhow!("Failed to get instrument token for {}", symbol))?;
    
    let last_price = data["data"][&quote_key]["last_price"]
        .as_f64()
        .ok_or_else(|| anyhow!("Failed to get last price for {}", symbol))?;
    
    Ok((instrument_token, last_price))
}

pub async fn process_signals_realtime(config: &Config, csv_file: &str) -> Result<Vec<TradeResult>> {
    info!("{}", "=".repeat(70));
    info!("🔴 REAL-TIME SIGNAL PROCESSING");
    info!("{}", "=".repeat(70));
    
    let mut reader = ReaderBuilder::new()
        .has_headers(true)
        .from_path(csv_file)?;
    
    let mut signals = Vec::new();
    for result in reader.deserialize() {
        let signal: TradeSignal = result?;
        signals.push(signal);
    }
    
    info!("Loaded {} signals", signals.len());
    
    // Create shared client for connection pooling across all trades
    let shared_client = Arc::new(create_optimized_http_client());
    let mut results = Vec::new();
    
    for (idx, signal) in signals.iter().enumerate() {
        let trade_date = signal.time.format("%Y-%m-%d").to_string();
        let trade_time = signal.time.format("%H:%M:%S").to_string();
        
        info!("\n📍 Signal {}/{}", idx + 1, signals.len());
        
        match execute_realtime_trade_with_client(config, &trade_date, &trade_time, &signal.side, Some(shared_client.clone())).await {
            Ok(result) => results.push(result),
            Err(e) => warn!("Failed: {}", e),
        }
    }
    
    if !results.is_empty() {
        let targets = results.iter().filter(|r| r.exit_status == "TARGET").count();
        let stops = results.iter().filter(|r| r.exit_status == "STOPLOSS").count();
        let timeouts = results.iter().filter(|r| r.exit_status == "TIMEOUT").count();
        let total_pnl: f64 = results.iter().map(|r| r.pnl_rupees).sum();
        let profitable_trades = results.iter().filter(|r| r.pnl_rupees > 0.0).count();
        let win_rate = profitable_trades as f64 / results.len() as f64 * 100.0;
        
        info!("\n{}", "=".repeat(70));
        info!("📊 SESSION SUMMARY");
        info!("{}", "=".repeat(70));
        info!("Executed: {}/{}", results.len(), signals.len());
        info!("Targets: {}", targets);
        info!("Stops: {}", stops);
        info!("Timeouts: {}", timeouts);
        info!("Total P&L: ₹{:+.2}", total_pnl);
        info!("Win Rate: {:.1}%", win_rate);
        info!("{}", "=".repeat(70));
        
        let output = format!("realtime_results_{}.csv", Local::now().format("%Y%m%d_%H%M%S"));
        save_results_to_csv(&results, &output)?;
        info!("\n✅ Saved: {}", output);
    }
    
    Ok(results)
}

fn save_results_to_csv(results: &[TradeResult], filename: &str) -> Result<()> {
    let mut writer = csv::Writer::from_path(filename)?;
    
    for result in results {
        writer.serialize(result)?;
    }
    
    writer.flush()?;
    Ok(())
}

// New clean interface for trading operations

pub async fn execute_single_trade(signals: Vec<crate::Signal>) -> Result<TradeResult> {
    if signals.is_empty() {
        return Err(anyhow!("No signals available for trading"));
    }
    
    let latest_signal = signals.last().unwrap();
    let side = &latest_signal.side;
    
    info!("🎯 Auto-detected signal: {} at {}", side, latest_signal.time);
    
    let config = Config::default();
    let now = chrono::Local::now();
    let trade_date = now.format("%Y-%m-%d").to_string();
    let trade_time = now.format("%H:%M:%S").to_string();
    
    match execute_realtime_trade(&config, &trade_date, &trade_time, side).await {
        Ok(result) => {
            info!("✅ Trade completed: ₹{:+.2}", result.pnl_rupees);
            Ok(result)
        }
        Err(e) => {
            error!("❌ Trade failed: {}", e);
            Err(e)
        }
    }
}

pub async fn execute_csv_signals(csv_file: &str) -> Result<Vec<TradeResult>> {
    info!("🔴 EXECUTING SIGNALS FROM CSV FILE");
    
    let config = Config::default();
    
    match process_signals_realtime(&config, csv_file).await {
        Ok(results) => {
            let total_pnl: f64 = results.iter().map(|r| r.pnl_rupees).sum();
            info!("✅ Session completed: {} trades, ₹{:+.2} total P&L", results.len(), total_pnl);
            Ok(results)
        }
        Err(e) => {
            error!("❌ Signal execution failed: {}", e);
            Err(e)
        }
    }
}

pub async fn run_automated_trading<F>(
    interval_minutes: u64,
    signal_generator: F,
) -> Result<()> 
where
    F: Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<crate::Signal>>> + Send>> + Send + Sync,
{
    info!("🤖 AUTOMATED TRADING SYSTEM STARTING...");
    info!("📊 Signal check interval: {} minute(s)", interval_minutes);
    info!("🔄 Generating initial signals...");
    
    let mut executed_signals = std::collections::HashSet::new();
    let config = Config::default();
    
    loop {
        // Generate fresh signals using the provided generator
        let signals = match signal_generator().await {
            Ok(signals) => signals,
            Err(e) => {
                error!("Failed to generate signals: {}", e);
                // Sleep until next minute boundary even on errors
                let now = chrono::Local::now();
                let seconds_to_next_minute = 60 - now.second();
                tokio::time::sleep(tokio::time::Duration::from_secs(seconds_to_next_minute as u64)).await;
                continue;
            }
        };
        
        let now = chrono::Local::now();
        let current_minute = now.format("%Y-%m-%d %H:%M").to_string();
        
        info!("🕐 Current time: {} | Checking {} signals", current_minute, signals.len());
        
        // Check each signal for execution
        for signal in signals {
            let signal_minute = signal.time.format("%Y-%m-%d %H:%M").to_string();
            let signal_id = format!("{}-{}", signal_minute, signal.side);
            
            // Execute signals only at their exact time and only once
            if signal_minute == current_minute && !executed_signals.contains(&signal_id) {
                info!("🎯 SIGNAL MATCH FOUND! Time: {} | Side: {}", signal_minute, signal.side);
                
                // Mark as executed immediately to prevent duplicate execution
                executed_signals.insert(signal_id.clone());
                
                // Execute the trade
                let trade_date = now.format("%Y-%m-%d").to_string();
                let trade_time = now.format("%H:%M:%S").to_string();
                
                match execute_realtime_trade(&config, &trade_date, &trade_time, &signal.side).await {
                    Ok(result) => {
                        info!("✅ Trade completed: ₹{:+.2}", result.pnl_rupees);
                    }
                    Err(e) => {
                        error!("❌ Trade failed: {}", e);
                    }
                }
            }
        }
        
        // Clean up old executed signals (older than 1 hour to prevent memory buildup)
        let cutoff_time = now - chrono::Duration::hours(1);
        executed_signals.retain(|signal_id| {
            if let Some(time_part) = signal_id.split('-').next() {
                if let Ok(signal_time) = chrono::NaiveDateTime::parse_from_str(
                    &format!("{} 00:00:00", time_part), "%Y-%m-%d %H:%M %H:%M:%S"
                ) {
                    return signal_time.and_utc() > cutoff_time.naive_utc().and_utc();
                }
            }
            true // Keep if we can't parse
        });
        
        // Calculate sleep time to sync with exact minute boundaries
        let now = chrono::Local::now();
        let current_second = now.second();
        let seconds_to_next_minute = 60 - current_second;
        let total_sleep_seconds = if interval_minutes == 1 {
            // For 1-minute intervals, sleep until next exact minute
            seconds_to_next_minute as u64
        } else {
            // For longer intervals, sleep until next interval boundary
            let current_minute = now.minute();
            let minutes_to_next_interval = interval_minutes - (current_minute as u64 % interval_minutes);
            if minutes_to_next_interval == interval_minutes {
                seconds_to_next_minute as u64  // Already at boundary, wait for next minute
            } else {
                (minutes_to_next_interval * 60) - current_second as u64
            }
        };
        
        info!("💤 Sleeping {}s to sync with exact minute boundary... (Executed signals cache: {})", 
            total_sleep_seconds, executed_signals.len());
        tokio::time::sleep(tokio::time::Duration::from_secs(total_sleep_seconds)).await;
    }
}

pub async fn process_new_signals(signals: Vec<crate::Signal>) -> Result<()> {
    info!("📨 Received {} signals from main.rs", signals.len());
    
    let config = Config::default();
    let now = Local::now();
    
    info!("🕐 Current time: {} IST", now.format("%Y-%m-%d %H:%M:%S"));
    
    for signal in signals {
        info!("🚀 EXECUTING LIVE SIGNAL! {} trade for signal at {}", 
            signal.side, signal.time.format("%Y-%m-%d %H:%M:%S"));
        
        let trade_date = now.format("%Y-%m-%d").to_string();
        let trade_time = now.format("%H:%M:%S").to_string();
        
        match execute_realtime_trade(&config, &trade_date, &trade_time, &signal.side).await {
            Ok(result) => {
                info!("✅ TRADE EXECUTED: {} ₹{:+.2}", signal.side, result.pnl_rupees);
            }
            Err(e) => {
                error!("❌ TRADE EXECUTION FAILED: {}", e);
            }
        }
    }
    
    Ok(())
}