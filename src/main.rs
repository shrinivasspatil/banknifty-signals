use chrono::{DateTime, Utc, Duration, Timelike, Local, TimeZone, Datelike};
use reqwest::{Client, ClientBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use std::sync::Arc;
use std::time::Duration as StdDuration;
use tokio::time::{sleep, Duration as TokioDuration, Instant};
use std::sync::Mutex;
use serde_json::Value;
use log::{info, warn, error};
use tokio::sync::RwLock;

// Consolidated single-file module - no external dependencies

const API_KEY: &str = "ebrksv6c1wemxukj";
const API_SECRET: &str = "94w1d14rnvglw5uqkibjsm69ehxm9jpc";
const ACCESS_TOKEN: &str = "GCIY2WrF1v1XVyXr1HpmRKTlmPtZOKzt";
const BASE_SYMBOL: &str = "BANKNIFTY";
const CONTRACT_TYPE: &str = "FUT";
const MONTHS_AHEAD: i32 = 3; // Generate 3 contracts (current, next, 2 months ahead)
const START_OFFSET: i32 = 0; // Start from current month
const DATA_INTERVAL: &str = "5minute";
const LOOKBACK_DAYS: i64 = 8;

// Trade execution constants
const LOT_SIZE: u32 = 35;
const NUM_LOTS: u32 = 2;
const TARGET_POINTS: f64 = 10.0;
const STOPLOSS_POINTS: f64 = 10.0;

// Phase 2: Historical data caching system
#[derive(Debug, Clone)]
struct CandleCache {
    candles: VecDeque<ParsedCandle>,
    last_update: DateTime<Utc>,
    last_candle_time: Option<DateTime<Utc>>,
}

impl CandleCache {
    fn new() -> Self {
        Self {
            candles: VecDeque::new(),
            last_update: Utc::now() - Duration::hours(1), // Force initial load
            last_candle_time: None,
        }
    }
    
    fn should_update(&self) -> bool {
        let now = Utc::now();
        now.signed_duration_since(self.last_update).num_minutes() >= 5
    }
    
    fn update_candles(&mut self, new_candles: Vec<ParsedCandle>) {
        if new_candles.is_empty() {
            return;
        }
        
        // Sort new candles by date
        let mut sorted_candles = new_candles;
        sorted_candles.sort_by(|a, b| a.date.cmp(&b.date));
        
        // Add new candles
        for candle in sorted_candles {
            // Avoid duplicates
            if self.last_candle_time.map_or(true, |last| candle.date > last) {
                self.candles.push_back(candle.clone());
                self.last_candle_time = Some(candle.date);
            }
        }
        
        // Remove candles older than LOOKBACK_DAYS
        let cutoff = Utc::now() - Duration::days(LOOKBACK_DAYS);
        while let Some(front) = self.candles.front() {
            if front.date < cutoff {
                self.candles.pop_front();
            } else {
                break;
            }
        }
        
        self.last_update = Utc::now();
    }
    
    fn get_candles(&self) -> Vec<ParsedCandle> {
        self.candles.iter().cloned().collect()
    }
}

// Phase 3: Real-time price cache for instant execution
#[derive(Debug, Clone)]
struct PriceCache {
    banknifty_spot: f64,
    option_prices: HashMap<String, f64>,
    last_update: Instant,
}

impl PriceCache {
    fn new() -> Self {
        Self {
            banknifty_spot: 0.0,
            option_prices: HashMap::new(),
            last_update: Instant::now(),
        }
    }
    
    fn is_fresh(&self) -> bool {
        self.last_update.elapsed().as_secs() < 5 // 5 second freshness
    }
    
    fn update_spot(&mut self, price: f64) {
        self.banknifty_spot = price;
        self.last_update = Instant::now();
    }
}

// Phase 4: Pre-computed execution data
#[derive(Debug, Clone)]
struct PrecomputedExecution {
    atm_strike: u32,
    ce_symbol: String,
    pe_symbol: String,
    spot_price: f64,
    computed_at: Instant,
}

impl PrecomputedExecution {
    fn new(spot_price: f64) -> Self {
        let atm_strike = ((spot_price / 100.0).round() * 100.0) as u32;
        let ce_symbol = generate_option_symbol(atm_strike, "CE");
        let pe_symbol = generate_option_symbol(atm_strike, "PE");
        
        Self {
            atm_strike,
            ce_symbol,
            pe_symbol,
            spot_price,
            computed_at: Instant::now(),
        }
    }
    
    fn is_valid(&self, current_spot: f64) -> bool {
        let spot_drift = (current_spot - self.spot_price).abs();
        let max_drift = 50.0; // 50 points max drift
        
        spot_drift < max_drift && self.computed_at.elapsed().as_secs() < 300 // 5 min validity
    }
    
    fn get_symbol(&self, side: &str) -> &str {
        match side {
            "CE" => &self.ce_symbol,
            "PE" => &self.pe_symbol,
            _ => &self.pe_symbol,
        }
    }
}

fn generate_option_symbol(strike: u32, option_type: &str) -> String {
    let now = Local::now();
    let month = if now.day() > 25 { 
        (now.month() % 12) + 1 
    } else { 
        now.month() 
    };
    let year = if month == 1 && now.month() == 12 { 
        now.year() + 1 
    } else { 
        now.year() 
    };
    
    let month_abbr = match month {
        1 => "JAN", 2 => "FEB", 3 => "MAR", 4 => "APR",
        5 => "MAY", 6 => "JUN", 7 => "JUL", 8 => "AUG",
        9 => "SEP", 10 => "OCT", 11 => "NOV", 12 => "DEC",
        _ => "JAN",
    };
    
    format!("BANKNIFTY{}{:02}{}{}{}", 
            year % 100, 
            month,
            month_abbr,
            strike,
            option_type)
}

lazy_static::lazy_static! {
    static ref CANDLE_CACHE: Mutex<HashMap<String, CandleCache>> = Mutex::new(HashMap::new());
    static ref PRICE_CACHE: Arc<RwLock<PriceCache>> = Arc::new(RwLock::new(PriceCache::new()));
    static ref EXECUTION_CACHE: Arc<RwLock<Option<PrecomputedExecution>>> = Arc::new(RwLock::new(None));
}

#[derive(Debug, Deserialize)]
struct KiteResponse<T> {
    status: String,
    data: T,
}

#[derive(Debug, Deserialize)]
struct LtpData {
    instrument_token: u32,
    last_price: f64,
}

type LtpResponse = HashMap<String, LtpData>;

#[derive(Debug, Deserialize)]
struct HistoricalDataResponse {
    candles: Vec<Vec<serde_json::Value>>,
}

#[derive(Debug)]
#[derive(Clone)]
struct ParsedCandle {
    date: DateTime<Utc>,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: u64,
}

#[derive(Debug, Clone)]
struct ProcessedCandle {
    date: DateTime<Utc>,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
    ema200: f64,
    rsi: f64,
    macd: f64,
    macd_signal: f64,
    adx: f64,
    volume_sma: f64,
    body_ratio: f64,
}

#[derive(Debug, Serialize, Clone)]
struct Signal {
    time: DateTime<Local>,
    side: String,
}

#[derive(Debug, Clone, Serialize)]
struct TradeResult {
    order_id: String,
    trade_date: String,
    trade_time: String,
    side: String,
    symbol: String,
    spot_price: f64,
    atm_strike: i32,
    expiry: String,
    entry_price: f64,
    target_price: f64,
    stoploss_price: f64,
    exit_status: String,
    exit_price: f64,
    exit_time: DateTime<Local>,
    pnl_points: f64,
    pnl_rupees: f64,
    lot_size: u32,
    num_lots: u32,
    total_quantity: u32,
}


#[derive(Clone)]
struct KiteClient {
    client: Client,
    api_key: &'static str,
    access_token: &'static str,
    base_url: &'static str,
}

impl KiteClient {
    fn new() -> Self {
        Self {
            client: Self::create_optimized_client(),
            api_key: API_KEY,
            access_token: ACCESS_TOKEN,
            base_url: "https://api.kite.trade",
        }
    }

    fn create_optimized_client() -> Client {
        ClientBuilder::new()
            .pool_max_idle_per_host(50)
            .pool_idle_timeout(StdDuration::from_secs(90))
            .timeout(StdDuration::from_secs(30))
            .connect_timeout(StdDuration::from_secs(10))
            .tcp_keepalive(StdDuration::from_secs(60))
            .tcp_nodelay(true)
            .build()
            .expect("Failed to create HTTP client")
    }

    fn new_with_shared_client(client: Arc<Client>) -> Self {
        Self {
            client: client.as_ref().clone(),
            api_key: API_KEY,
            access_token: ACCESS_TOKEN,
            base_url: "https://api.kite.trade",
        }
    }


    async fn get_historical_data(&self, instrument_token: u32, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<ParsedCandle>> {
        let url = format!(
            "{}/instruments/historical/{}/{}?from={}&to={}",
            self.base_url,
            instrument_token,
            DATA_INTERVAL,
            from.format("%Y-%m-%d"),
            to.format("%Y-%m-%d")
        );

        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow!("Failed to fetch historical data: {}", response.status()));
        }

        let kite_response: KiteResponse<HistoricalDataResponse> = response.json().await?;
        
        let parsed_candles: Vec<ParsedCandle> = kite_response.data.candles
            .into_iter()
            .filter_map(|candle_array| {
                if candle_array.len() >= 6 {
                    let date_str = candle_array[0].as_str()?;
                    let open = candle_array[1].as_f64()?;
                    let high = candle_array[2].as_f64()?;
                    let low = candle_array[3].as_f64()?;
                    let close = candle_array[4].as_f64()?;
                    let volume = candle_array[5].as_u64()?;
                    
                    if let Ok(parsed_date) = chrono::DateTime::parse_from_str(date_str, "%Y-%m-%dT%H:%M:%S%z") {
                        Some(ParsedCandle {
                            date: parsed_date.with_timezone(&Utc),
                            open,
                            high,
                            low,
                            close,
                            volume,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect();
        
        Ok(parsed_candles)
    }

    async fn get_banknifty_spot_price(&self) -> Result<f64> {
        // Phase 3: Check cache first for instant response
        {
            let price_cache = PRICE_CACHE.read().await;
            if price_cache.is_fresh() && price_cache.banknifty_spot > 0.0 {
                return Ok(price_cache.banknifty_spot);
            }
        }
        
        // Fetch from API if cache miss or stale
        let url = "https://api.kite.trade/quote/ltp?i=NSE:NIFTY%20BANK";
        
        let response = self.client
            .get(url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("Failed to fetch BANKNIFTY spot price: {}", response.status()));
        }
        
        let data: Value = response.json().await?;
        
        let spot_price = data["data"]["NSE:NIFTY BANK"]["last_price"]
            .as_f64()
            .ok_or_else(|| anyhow!("Failed to parse BANKNIFTY spot price from response"))?;
        
        // Update cache
        {
            let mut price_cache = PRICE_CACHE.write().await;
            price_cache.update_spot(spot_price);
        }
        
        Ok(spot_price)
    }

    async fn get_option_ltp(&self, symbol: &str) -> Result<f64> {
        let url = format!("https://api.kite.trade/quote/ltp?i=NFO:{}", symbol);
        
        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("Failed to fetch option LTP: {}", response.status()));
        }
        
        let data: Value = response.json().await?;
        let key = format!("NFO:{}", symbol);
        
        data["data"][&key]["last_price"]
            .as_f64()
            .ok_or_else(|| anyhow!("Failed to parse option LTP from response"))
    }

    async fn get_real_time_candle(&self, symbol: &str) -> Result<ParsedCandle> {
        let url = format!("https://api.kite.trade/quote?i=NFO:{}", symbol);
        
        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("Failed to fetch real-time quote for {}: {}", symbol, response.status()));
        }
        
        let data: Value = response.json().await?;
        let key = format!("NFO:{}", symbol);
        let quote = &data["data"][&key];
        
        let open = quote["ohlc"]["open"].as_f64().unwrap_or(0.0);
        let high = quote["ohlc"]["high"].as_f64().unwrap_or(0.0);
        let low = quote["ohlc"]["low"].as_f64().unwrap_or(0.0);
        let close = quote["last_price"].as_f64().unwrap_or(0.0);
        let volume = quote["volume"].as_u64().unwrap_or(0);
        
        let now = Utc::now();
        let current_minute = now.minute();
        let aligned_minute = (current_minute / 5) * 5;
        let candle_time = now.with_minute(aligned_minute).unwrap().with_second(0).unwrap().with_nanosecond(0).unwrap();
        
        Ok(ParsedCandle {
            date: candle_time,
            open,
            high,
            low,
            close,
            volume,
        })
    }

    async fn check_order_status(&self, order_id: &str) -> Result<String> {
        let url = format!("https://api.kite.trade/orders/{}", order_id);
        
        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("Failed to check order status: {}", response.status()));
        }
        
        let data: Value = response.json().await?;
        
        let status = data["data"][0]["status"]
            .as_str()
            .ok_or_else(|| anyhow!("Failed to parse order status"))?;
        
        Ok(status.to_string())
    }

    async fn wait_for_order_fill(&self, order_id: &str, timeout_seconds: u64) -> Result<bool> {
        let start_time = std::time::Instant::now();
        let timeout_duration = std::time::Duration::from_secs(timeout_seconds);
        
        loop {
            if start_time.elapsed() > timeout_duration {
                warn!("⏰ Order fill timeout after {} seconds for order {}", timeout_seconds, order_id);
                return Ok(false);
            }
            
            match self.check_order_status(order_id).await {
                Ok(status) => {
                    info!("📊 Order {} status: {}", order_id, status);
                    
                    match status.as_str() {
                        "COMPLETE" => {
                            info!("✅ Order {} filled successfully", order_id);
                            return Ok(true);
                        }
                        "REJECTED" | "CANCELLED" => {
                            warn!("❌ Order {} was {} - no position created", order_id, status);
                            return Ok(false);
                        }
                        "OPEN" | "TRIGGER_PENDING" => {
                            // Still pending, continue waiting
                            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                        }
                        _ => {
                            warn!("⚠️ Unknown order status: {} for order {}", status, order_id);
                            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                        }
                    }
                }
                Err(e) => {
                    warn!("❌ Failed to check order status: {}", e);
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    async fn place_order(&self, symbol: &str, side: &str) -> Result<TradeResult> {
        info!("🔴 PLACING REAL ORDER IN ZERODHA ACCOUNT: {} - {}", symbol, side);
        
        let spot_price = self.get_banknifty_spot_price().await?;
        let atm_strike = get_atm_strike(spot_price);
        
        // Get current option price for entry
        let entry_price = self.get_option_ltp(symbol).await.unwrap_or(150.0);
        
        // Calculate target and stoploss prices
        let target_price = entry_price + TARGET_POINTS;
        let stoploss_price = entry_price - STOPLOSS_POINTS;
        
        let now = Local::now();
        let total_quantity = LOT_SIZE * NUM_LOTS;
        
        info!("📊 Entry: ₹{:.2} | Target: ₹{:.2} | SL: ₹{:.2}", entry_price, target_price, stoploss_price);
        
        // PLACE ACTUAL ORDER using Kite Connect API
        let order_params = format!(
            "variety=regular&exchange=NFO&tradingsymbol={}&transaction_type=BUY&order_type=MARKET&quantity={}&product=MIS",
            symbol, total_quantity
        );
        
        let response = self.client
            .post("https://api.kite.trade/orders/regular")
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, self.access_token))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(order_params)
            .send()
            .await?;
        
        if response.status().is_success() {
            let order_response: serde_json::Value = response.json().await?;
            let order_id = order_response["data"]["order_id"].as_str().unwrap_or("unknown");
            
            info!("✅ REAL ORDER PLACED SUCCESSFULLY!");
            info!("📋 Order ID: {}", order_id);
            info!("🎯 Symbol: {}", symbol);
            info!("💰 Quantity: {} shares", total_quantity);
            
            Ok(TradeResult {
                order_id: order_id.to_string(),
                trade_date: now.format("%Y-%m-%d").to_string(),
                trade_time: now.format("%H:%M:%S").to_string(),
                side: side.to_string(),
                symbol: symbol.to_string(),
                spot_price,
                atm_strike,
                expiry: get_nearest_expiry_date(),
                entry_price,
                target_price,
                stoploss_price,
                exit_status: "PLACED".to_string(),
                exit_price: 0.0,
                exit_time: now,
                pnl_points: 0.0,
                pnl_rupees: 0.0,
                lot_size: LOT_SIZE,
                num_lots: NUM_LOTS,
                total_quantity,
            })
        } else {
            let error_text = response.text().await?;
            Err(anyhow!("Order placement failed: {}", error_text))
        }
    }
}


// Exponential Moving Average calculation matching Python ta library
fn calculate_ema(prices: &[f64], period: usize) -> Vec<f64> {
    let mut ema = vec![0.0; prices.len()];
    if prices.is_empty() || period == 0 {
        return ema;
    }

    let alpha = 2.0 / (period as f64 + 1.0);
    
    // Initialize with first non-zero price or calculate SMA for first period
    if prices.len() >= period {
        // Calculate SMA for the first period
        let sma = prices[..period].iter().sum::<f64>() / period as f64;
        ema[period - 1] = sma;
        
        // Calculate EMA for remaining periods
        for i in period..prices.len() {
            ema[i] = (prices[i] * alpha) + (ema[i - 1] * (1.0 - alpha));
        }
    }

    ema
}

// Wilder's Smoothing Method (used for ADX and RSI)
fn calculate_wilder_smoothing(values: &[f64], period: usize) -> Vec<f64> {
    let mut smoothed = vec![0.0; values.len()];
    if values.is_empty() || period == 0 || values.len() < period {
        return smoothed;
    }

    // First smoothed value is SMA of first period
    let first_avg = values[..period].iter().sum::<f64>() / period as f64;
    smoothed[period - 1] = first_avg;

    // Subsequent values use Wilder's smoothing: 
    // Current = ((Previous * (period - 1)) + Current Value) / period
    for i in period..values.len() {
        smoothed[i] = ((smoothed[i - 1] * (period as f64 - 1.0)) + values[i]) / period as f64;
    }

    smoothed
}

// RSI calculation using Wilder's smoothing method to match Python ta library
fn calculate_rsi(prices: &[f64], period: usize) -> Vec<f64> {
    let mut rsi = vec![0.0; prices.len()];
    if prices.len() < period + 1 {
        return rsi;
    }

    // Calculate price changes
    let mut gains = vec![0.0; prices.len()];
    let mut losses = vec![0.0; prices.len()];

    for i in 1..prices.len() {
        let change = prices[i] - prices[i - 1];
        gains[i] = if change > 0.0 { change } else { 0.0 };
        losses[i] = if change < 0.0 { -change } else { 0.0 };
    }

    // Apply Wilder's smoothing to gains and losses
    let smoothed_gains = calculate_wilder_smoothing(&gains, period);
    let smoothed_losses = calculate_wilder_smoothing(&losses, period);

    // Calculate RSI values
    for i in period..prices.len() {
        let avg_gain = smoothed_gains[i];
        let avg_loss = smoothed_losses[i];
        
        if avg_loss != 0.0 {
            let rs = avg_gain / avg_loss;
            rsi[i] = 100.0 - (100.0 / (1.0 + rs));
        } else {
            rsi[i] = 100.0; // All gains, no losses
        }
    }

    rsi
}

// MACD calculation using corrected EMA to match Python ta library
fn calculate_macd(prices: &[f64], fast: usize, slow: usize, signal: usize) -> (Vec<f64>, Vec<f64>) {
    let ema_fast = calculate_ema(prices, fast);
    let ema_slow = calculate_ema(prices, slow);
    
    // Calculate MACD line (EMA_fast - EMA_slow)
    let mut macd_line = vec![0.0; prices.len()];
    for i in 0..prices.len() {
        macd_line[i] = ema_fast[i] - ema_slow[i];
    }
    
    // Calculate signal line (EMA of MACD line)
    let signal_line = calculate_ema(&macd_line, signal);
    (macd_line, signal_line)
}

// ADX calculation using Wilder's smoothing method to match Python ta library
fn calculate_adx(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Vec<f64> {
    let adx = vec![0.0; closes.len()];
    if closes.len() < (period * 2) + 1 { // Need at least 2*period + 1 for proper ADX
        return adx;
    }

    // Step 1: Calculate True Range (TR), +DM, and -DM
    let mut tr = vec![0.0; closes.len()];
    let mut plus_dm = vec![0.0; closes.len()];
    let mut minus_dm = vec![0.0; closes.len()];

    for i in 1..closes.len() {
        // True Range calculation
        let hl = highs[i] - lows[i];
        let hc = (highs[i] - closes[i - 1]).abs();
        let lc = (lows[i] - closes[i - 1]).abs();
        tr[i] = hl.max(hc).max(lc);

        // Directional Movement calculation
        let up_move = highs[i] - highs[i - 1];
        let down_move = lows[i - 1] - lows[i];
        
        if up_move > down_move && up_move > 0.0 {
            plus_dm[i] = up_move;
        }
        
        if down_move > up_move && down_move > 0.0 {
            minus_dm[i] = down_move;
        }
    }

    // Step 2: Apply Wilder's smoothing to TR, +DM, and -DM
    let smoothed_tr = calculate_wilder_smoothing(&tr, period);
    let smoothed_plus_dm = calculate_wilder_smoothing(&plus_dm, period);
    let smoothed_minus_dm = calculate_wilder_smoothing(&minus_dm, period);

    // Step 3: Calculate +DI and -DI
    let mut plus_di = vec![0.0; closes.len()];
    let mut minus_di = vec![0.0; closes.len()];
    
    for i in period..closes.len() {
        if smoothed_tr[i] != 0.0 {
            plus_di[i] = 100.0 * smoothed_plus_dm[i] / smoothed_tr[i];
            minus_di[i] = 100.0 * smoothed_minus_dm[i] / smoothed_tr[i];
        }
    }

    // Step 4: Calculate DX (Directional Index)
    let mut dx = vec![0.0; closes.len()];
    for i in period..closes.len() {
        let di_sum = plus_di[i] + minus_di[i];
        if di_sum != 0.0 {
            dx[i] = 100.0 * (plus_di[i] - minus_di[i]).abs() / di_sum;
        }
    }

    // Step 5: Apply Wilder's smoothing to DX to get ADX
    let smoothed_adx = calculate_wilder_smoothing(&dx, period);
    
    // The ADX starts at index 2*period-1 because we need period days for DI calculation
    // and then another period days to smooth DX into ADX
    smoothed_adx
}

fn calculate_sma(values: &[f64], period: usize) -> Vec<f64> {
    let mut sma = vec![0.0; values.len()];
    if values.len() < period {
        return sma;
    }

    for i in period - 1..values.len() {
        let start_idx = i.saturating_sub(period - 1);
        let sum: f64 = values[start_idx..=i].iter().sum();
        sma[i] = sum / period as f64;
    }

    sma
}

// Trade execution utility functions
fn get_atm_strike(spot_price: f64) -> i32 {
    ((spot_price / 100.0).round() * 100.0) as i32
}

fn get_nearest_expiry_date() -> String {
    let today = chrono::Local::now().date_naive();
    let days_to_thursday = (4 - today.weekday().num_days_from_monday()) % 7;
    let expiry_date = if days_to_thursday == 0 {
        today + chrono::Duration::days(7)
    } else {
        today + chrono::Duration::days(days_to_thursday as i64)
    };
    expiry_date.format("%Y-%m-%d").to_string()
}

fn create_option_symbol(spot_price: f64, side: &str) -> String {
    let atm_strike = get_atm_strike(spot_price);
    let today = chrono::Local::now().date_naive();
    let days_to_thursday = (4 - today.weekday().num_days_from_monday()) % 7;
    let expiry_date = if days_to_thursday == 0 {
        today + chrono::Duration::days(7)
    } else {
        today + chrono::Duration::days(days_to_thursday as i64)
    };
    
    let year = expiry_date.format("%y");
    let month = expiry_date.format("%b").to_string().to_uppercase();
    format!("BANKNIFTY{}{}{}{}", year, month, atm_strike, side)
}

fn get_futures_symbols() -> Vec<String> {
    let mut symbols = Vec::new();
    let now = Utc::now();

    for i in START_OFFSET..START_OFFSET + MONTHS_AHEAD {
        let future_date = now + Duration::days(30 * i as i64);
        let year = future_date.format("%y").to_string();
        let month = future_date.format("%b").to_string().to_uppercase();
        let symbol = format!("{}{}{}{}", BASE_SYMBOL, year, month, CONTRACT_TYPE);
        symbols.push(symbol);
    }

    symbols
}


#[derive(Parser)]
#[command(name = "banknifty-signals")]
#[command(about = "BANKNIFTY Options Signal Generator and Trading System")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Generate,
    Monitor,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    
    let cli = Cli::parse();
    
    match cli.command {
        Commands::Generate => run_signal_generation().await,
        Commands::Monitor => run_continuous_monitoring().await,
    }
}

async fn run_signal_generation() -> Result<()> {
    
    let kite_client = Arc::new(KiteClient::new());
    let symbols = get_futures_symbols();
    
    let mut all_signals: Vec<Signal> = Vec::new();
    
    // Process symbols in parallel for better performance
    let mut tasks = Vec::new();
    
    for symbol in symbols {
        let client = Arc::clone(&kite_client);
        let task = tokio::spawn(async move {
            process_single_symbol(client, symbol).await
        });
        tasks.push(task);
    }
    
    // Wait for all parallel tasks to complete
    for task in tasks {
        match task.await {
            Ok(Ok(signals)) => all_signals.extend(signals),
            Ok(Err(e)) => eprintln!("Error processing symbol: {}", e),
            Err(e) => eprintln!("Task join error: {}", e),
        }
    }

    all_signals.sort_by(|a, b| a.time.cmp(&b.time));
    
    // Print all signals generated to match Python format
    println!("\nBACKTEST COMPLETE");
    for (i, signal) in all_signals.iter().enumerate() {
        println!("Signal {}: {} {}", i+1, signal.time.format("%Y-%m-%d %H:%M:%S"), signal.side);
    }
    
    Ok(())
}

// Parallel processing function for individual symbols
async fn process_single_symbol(kite_client: Arc<KiteClient>, symbol: String) -> Result<Vec<Signal>> {
    println!("Fetching historical data for {}...", symbol);
    
    let url = format!("{}/quote/ltp?i=NFO:{}", kite_client.base_url, symbol);
    let response = kite_client.client
        .get(&url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", kite_client.api_key, kite_client.access_token))
        .send()
        .await;
    
    match response {
        Ok(resp) if resp.status().is_success() => {
            let kite_response: Result<KiteResponse<LtpResponse>, _> = resp.json().await;
            match kite_response {
                Ok(data) => {
                    let key = format!("NFO:{}", symbol);
                    if let Some(ltp_data) = data.data.get(&key) {
                        let token = ltp_data.instrument_token;
                        let to = Utc::now();
                        let from = to - Duration::days(LOOKBACK_DAYS);
                        
                        match kite_client.get_historical_data(token, from, to).await {
                            Ok(candles) => {
                                if !candles.is_empty() {
                                    println!("DEBUG: {} has {} candles from {} to {}", symbol, candles.len(), 
                                        candles.first().unwrap().date.format("%Y-%m-%d %H:%M:%S"),
                                        candles.last().unwrap().date.format("%Y-%m-%d %H:%M:%S"));
                                    let processed = process_candles(candles);
                                    let signals = apply_strategy(&processed);
                                    println!("DEBUG: {} generated {} signals", symbol, signals.len());
                                    return Ok(signals);
                                }
                            }
                            Err(e) => {
                                println!("ERROR: Failed to get historical data for {}: {}", symbol, e);
                            }
                        }
                    } else {
                        println!("ERROR: No LTP data found for {}", symbol);
                    }
                }
                Err(e) => {
                    println!("ERROR: Failed to parse LTP response for {}: {}", symbol, e);
                }
            }
        }
        Err(e) => {
            println!("ERROR: Failed to fetch LTP for {}: {}", symbol, e);
        }
        Ok(resp) => {
            println!("ERROR: Non-success status for {}: {}", symbol, resp.status());
        }
    }
    
    Ok(Vec::new())
}

fn process_candles(candles: Vec<ParsedCandle>) -> Vec<ProcessedCandle> {
    let len = candles.len();
    
    // Pre-allocate vectors with known size for better performance
    let mut closes = Vec::with_capacity(len);
    let mut highs = Vec::with_capacity(len);
    let mut lows = Vec::with_capacity(len);
    let mut volumes = Vec::with_capacity(len);
    
    // Single pass to extract all values
    for candle in &candles {
        closes.push(candle.close);
        highs.push(candle.high);
        lows.push(candle.low);
        volumes.push(candle.volume as f64);
    }

    let ema200 = calculate_ema(&closes, 200);
    let rsi = calculate_rsi(&closes, 14);
    let (macd, macd_signal) = calculate_macd(&closes, 12, 26, 9);
    let adx = calculate_adx(&highs, &lows, &closes, 14);
    let volume_sma = calculate_sma(&volumes, 5);

    // Pre-allocate result vector for better memory performance
    let mut result = Vec::with_capacity(len);
    
    for (i, candle) in candles.into_iter().enumerate() {
        result.push(ProcessedCandle {
            date: candle.date,
            open: candle.open,
            high: candle.high,
            low: candle.low,
            close: candle.close,
            volume: candle.volume as f64,
            ema200: ema200.get(i).copied().unwrap_or(0.0),
            rsi: rsi.get(i).copied().unwrap_or(0.0),
            macd: macd.get(i).copied().unwrap_or(0.0),
            macd_signal: macd_signal.get(i).copied().unwrap_or(0.0),
            adx: adx.get(i).copied().unwrap_or(0.0),
            volume_sma: volume_sma.get(i).copied().unwrap_or(0.0),
            body_ratio: if candle.high != candle.low {
                (candle.close - candle.open).abs() / (candle.high - candle.low)
            } else { 0.0 },
        });
    }
    
    result
}

fn apply_strategy(candles: &[ProcessedCandle]) -> Vec<Signal> {
    let mut signals = Vec::new();
    let mut last_trade_time: Option<DateTime<Utc>> = None;

    for i in 200..candles.len() {
        let candle = &candles[i];
        
        
        if candle.volume < 1.5 * candle.volume_sma || candle.body_ratio < 0.7 {
            continue;
        }
        
        if let Some(last_time) = last_trade_time {
            if (candle.date - last_time).num_seconds() < 1 {
                continue;
            }
        }

        if candle.close > candle.ema200 
            && candle.rsi > 62.0 
            && candle.macd > candle.macd_signal 
            && candle.adx > 25.0 {
            
            let ist_time = convert_utc_to_ist(candle.date);
            signals.push(Signal {
                time: ist_time,
                side: "CE".to_string(),
            });
            last_trade_time = Some(candle.date);
        }
        else if candle.close < candle.ema200 
            && candle.rsi < 38.0 
            && candle.macd < candle.macd_signal 
            && candle.adx > 25.0 {
            
            let ist_time = convert_utc_to_ist(candle.date);
            signals.push(Signal {
                time: ist_time,
                side: "PE".to_string(),
            });
            last_trade_time = Some(candle.date);
        }
    }
    
    signals
}

fn convert_utc_to_ist(utc_time: DateTime<Utc>) -> DateTime<Local> {
    let utc_naive = utc_time.naive_utc();
    let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
    let ist_datetime = ist_offset.from_utc_datetime(&utc_naive);
    ist_datetime.with_timezone(&Local)
}

// Consolidated trade execution and monitoring functions
async fn execute_matching_signals(signals: Vec<Signal>, kite_client: &KiteClient) -> Result<()> {
    info!("📨 Processing {} signals for trade execution", signals.len());
    
    let now = Local::now();
    info!("🕐 Current time: {} IST", now.format("%Y-%m-%d %H:%M:%S"));
    
    for signal in signals {
        info!("🚀 EXECUTING LIVE SIGNAL! {} trade for signal at {}", 
            signal.side, signal.time.format("%Y-%m-%d %H:%M:%S"));
        
        match execute_trade(&signal, kite_client).await {
            Ok(mut trade_result) => {
                info!("✅ ORDER PLACED: {} - Order ID: {} - Entry: ₹{:.2}", 
                    signal.side, trade_result.order_id, trade_result.entry_price);
                
                // Wait for order fill confirmation (30 second timeout)
                info!("⏳ Waiting for order fill confirmation...");
                match kite_client.wait_for_order_fill(&trade_result.order_id, 30).await {
                    Ok(true) => {
                        // Order filled successfully - update status and start monitoring
                        trade_result.exit_status = "ACTIVE".to_string();
                        info!("✅ ORDER FILLED: {} - Starting monitoring", trade_result.order_id);
                        
                        // Start continuous monitoring
                        if let Err(e) = monitor_trade(&mut trade_result, kite_client).await {
                            error!("❌ Trade monitoring failed: {}", e);
                        } else {
                            info!("✅ TRADE COMPLETED: {} - PnL: ₹{:+.2}", 
                                trade_result.side, trade_result.pnl_rupees);
                        }
                    }
                    Ok(false) => {
                        // Order not filled or rejected
                        trade_result.exit_status = "NOT_FILLED".to_string();
                        warn!("❌ ORDER NOT FILLED: {} - No position created, skipping monitoring", trade_result.order_id);
                    }
                    Err(e) => {
                        error!("❌ Failed to check order status: {} - Skipping monitoring", e);
                        trade_result.exit_status = "UNKNOWN".to_string();
                    }
                }
            }
            Err(e) => {
                error!("❌ TRADE EXECUTION FAILED: {}", e);
            }
        }
    }
    
    Ok(())
}

async fn execute_trade(signal: &Signal, kite_client: &KiteClient) -> Result<TradeResult> {
    let execution_start = Instant::now();
    info!("🔴 LIVE OPTIONS TRADE EXECUTION");
    
    // Phase 4: Use pre-computed execution data for instant execution
    let (spot_price, option_symbol) = {
        let execution_cache = EXECUTION_CACHE.read().await;
        
        if let Some(ref precomputed) = *execution_cache {
            let current_spot = kite_client.get_banknifty_spot_price().await?;
            
            if precomputed.is_valid(current_spot) {
                info!("⚡ Using pre-computed execution data");
                (current_spot, precomputed.get_symbol(&signal.side).to_string())
            } else {
                info!("🔄 Recomputing execution data (spot drift detected)");
                drop(execution_cache); // Release read lock
                
                let new_precomputed = PrecomputedExecution::new(current_spot);
                let symbol = new_precomputed.get_symbol(&signal.side).to_string();
                
                // Update cache
                {
                    let mut execution_cache = EXECUTION_CACHE.write().await;
                    *execution_cache = Some(new_precomputed);
                }
                
                (current_spot, symbol)
            }
        } else {
            // First time - compute and cache
            drop(execution_cache); // Release read lock
            let spot_price = kite_client.get_banknifty_spot_price().await?;
            let new_precomputed = PrecomputedExecution::new(spot_price);
            let symbol = new_precomputed.get_symbol(&signal.side).to_string();
            
            // Update cache
            {
                let mut execution_cache = EXECUTION_CACHE.write().await;
                *execution_cache = Some(new_precomputed);
            }
            
            (spot_price, symbol)
        }
    };
    
    info!("📊 Spot Price: ₹{:.2}", spot_price);
    info!("📊 Option Symbol: {}", option_symbol);
    info!("📊 Side: {}", signal.side);
    
    // Place the order with optimized symbol
    let mut trade_result = kite_client.place_order(&option_symbol, &signal.side).await?;
    trade_result.symbol = option_symbol;
    
    let execution_time = execution_start.elapsed();
    info!("⚡ Trade execution completed in {}ms", execution_time.as_millis());
    
    Ok(trade_result)
}

async fn monitor_trade(trade_result: &mut TradeResult, kite_client: &KiteClient) -> Result<()> {
    info!("👁️  Starting continuous trade monitoring for {}", trade_result.symbol);
    info!("🎯 Target: ₹{:.2} | 🛑 Stoploss: ₹{:.2}", trade_result.target_price, trade_result.stoploss_price);
    
    let start_time = Instant::now();
    let timeout_duration = StdDuration::from_secs(60 * 60); // 1 hour timeout
    
    loop {
        // Check for timeout
        if start_time.elapsed() > timeout_duration {
            trade_result.exit_status = "TIMEOUT".to_string();
            trade_result.exit_time = Local::now();
            trade_result.exit_price = trade_result.entry_price;
            trade_result.pnl_points = 0.0;
            trade_result.pnl_rupees = 0.0;
            warn!("⏰ Trade timed out after 1 hour");
            break;
        }
        
        // Get current option price
        match kite_client.get_option_ltp(&trade_result.symbol).await {
            Ok(current_price) => {
                let pnl_points = current_price - trade_result.entry_price;
                let pnl_rupees = pnl_points * trade_result.total_quantity as f64;
                
                // Check target hit
                if current_price >= trade_result.target_price {
                    trade_result.exit_status = "TARGET_HIT".to_string();
                    trade_result.exit_price = current_price;
                    trade_result.exit_time = Local::now();
                    trade_result.pnl_points = pnl_points;
                    trade_result.pnl_rupees = pnl_rupees;
                    info!("🎯 TARGET HIT! Exit: ₹{:.2} | PnL: ₹{:+.2}", current_price, pnl_rupees);
                    break;
                }
                
                // Check stoploss hit
                if current_price <= trade_result.stoploss_price {
                    trade_result.exit_status = "STOPLOSS_HIT".to_string();
                    trade_result.exit_price = current_price;
                    trade_result.exit_time = Local::now();
                    trade_result.pnl_points = pnl_points;
                    trade_result.pnl_rupees = pnl_rupees;
                    warn!("🛑 STOPLOSS HIT! Exit: ₹{:.2} | PnL: ₹{:+.2}", current_price, pnl_rupees);
                    break;
                }
                
                // Log current status every 30 seconds
                if start_time.elapsed().as_secs() % 30 == 0 {
                    info!("📊 Current: ₹{:.2} | PnL: ₹{:+.2} | Time: {:.0}s", 
                        current_price, pnl_rupees, start_time.elapsed().as_secs());
                }
            }
            Err(e) => {
                warn!("❌ Failed to get current price: {}", e);
            }
        }
        
        // Wait 1 second before next tick check
        sleep(TokioDuration::from_secs(1)).await;
    }
    
    Ok(())
}


async fn run_continuous_monitoring() -> Result<()> {
    println!("🚀 Starting BANKNIFTY Signal Generator - Continuous Mode");
    println!("📊 Running every 5 minutes at exact intervals (9:15, 9:20, 9:25, etc.)");
    println!("🕒 All times in IST (Indian Standard Time)");
    println!("{}", "=".repeat(70));
    
    let kite_client = KiteClient::new();
    
    // Wait for next 5-minute boundary
    wait_for_next_5_minute_interval().await;
    
    loop {
        let start_time = Instant::now();
        let now = Local::now();
        
        println!("\n🔄 Cycle Start: {}", now.format("%Y-%m-%d %H:%M:%S IST"));
        println!("🕐 Running at 5-minute interval: {}:{:02}", now.hour(), now.minute());
        
        let mut all_signals: Vec<Signal> = Vec::new();
        let symbols = get_futures_symbols();
        
        // Phase 1 Optimization: Concurrent signal processing
        let processing_start = Instant::now();
        
        let futures: Vec<_> = symbols.iter()
            .map(|symbol| {
                let kite_client = kite_client.clone();
                let symbol = symbol.clone();
                tokio::spawn(async move {
                    (symbol.clone(), fetch_and_process_symbol(&kite_client, &symbol).await)
                })
            })
            .collect();
        
        let results = futures::future::join_all(futures).await;
        
        for result in results {
            match result {
                Ok((symbol, signal_result)) => {
                    match signal_result {
                        Ok(signals) => {
                            if !signals.is_empty() {
                                println!("📈 {} generated {} signals", symbol, signals.len());
                                all_signals.extend(signals);
                            }
                        }
                        Err(e) => {
                            println!("❌ Error processing {}: {}", symbol, e);
                        }
                    }
                }
                Err(e) => {
                    println!("❌ Task error: {}", e);
                }
            }
        }
        
        let processing_time = processing_start.elapsed();
        println!("⚡ Concurrent processing completed in {}ms", processing_time.as_millis());
        
        // Phase 4: Pre-compute execution data at cycle start for instant trades
        let precompute_start = Instant::now();
        if let Ok(spot_price) = kite_client.get_banknifty_spot_price().await {
            let precomputed = PrecomputedExecution::new(spot_price);
            {
                let mut execution_cache = EXECUTION_CACHE.write().await;
                *execution_cache = Some(precomputed);
            }
            let precompute_time = precompute_start.elapsed();
            println!("⚡ Execution data pre-computed in {}ms", precompute_time.as_millis());
        }
        
        if !all_signals.is_empty() {
            all_signals.sort_by(|a, b| a.time.cmp(&b.time));
            
            println!("🎯 NEW SIGNALS DETECTED:");
            for signal in &all_signals {
                println!("  📍 {} - {} signal", 
                    signal.time.format("%Y-%m-%d %H:%M:%S IST"), 
                    signal.side);
            }
            
            // Execute ONLY signals that match EXACT current date and time
            let now = chrono::Local::now();
            let current_date = now.format("%Y-%m-%d").to_string();
            let current_hour_min = now.format("%H:%M").to_string();
            
            let current_signals: Vec<Signal> = all_signals.into_iter()
                .filter(|signal| {
                    let signal_date = signal.time.format("%Y-%m-%d").to_string();
                    let signal_hour_min = signal.time.format("%H:%M").to_string();
                    signal_date == current_date && signal_hour_min == current_hour_min
                })
                .collect();
            
            if !current_signals.is_empty() {
                println!("⚡ EXECUTING {} SIGNALS FOR CURRENT TIME {}!", current_signals.len(), current_hour_min);
                for signal in &current_signals {
                    println!("  🚀 EXECUTING NOW: {} - {} signal", 
                        signal.time.format("%Y-%m-%d %H:%M:%S IST"), 
                        signal.side);
                }
                
                // Execute trades immediately for current time signals only
                if let Err(e) = execute_matching_signals(current_signals, &kite_client).await {
                    println!("❌ Failed to execute trades: {}", e);
                }
            } else {
                println!("📊 No signals for current time {} - only historical signals found", current_hour_min);
            }
        } else {
            println!("📊 No new signals detected");
        }
        
        let elapsed = start_time.elapsed();
        println!("⚡ Cycle completed in {:.2}ms", elapsed.as_millis());
        
        // Wait for next 5-minute boundary
        wait_for_next_5_minute_interval().await;
    }
}

async fn wait_for_next_5_minute_interval() {
    let now = Local::now();
    let current_minute = now.minute();
    let current_second = now.second();
    
    // Calculate minutes to next 5-minute boundary
    let minutes_to_next_interval = 5 - (current_minute % 5);
    
    let total_seconds_to_wait = if minutes_to_next_interval == 5 {
        // Already at a 5-minute boundary, wait for next one
        (5 * 60) - current_second
    } else {
        // Wait for next 5-minute boundary
        (minutes_to_next_interval * 60) - current_second
    } as u64;
    
    let next_run_time = now + chrono::Duration::seconds(total_seconds_to_wait as i64);
    
    println!("💤 Sleeping until next 5-minute interval: {} ({}s)", 
        next_run_time.format("%H:%M:%S"), 
        total_seconds_to_wait);
    
    sleep(TokioDuration::from_secs(total_seconds_to_wait)).await;
}

async fn fetch_and_process_symbol(kite_client: &KiteClient, symbol: &str) -> Result<Vec<Signal>> {
    let url = format!("{}/quote/ltp?i=NFO:{}", kite_client.base_url, symbol);
    let response = kite_client.client
        .get(&url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", kite_client.api_key, kite_client.access_token))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(anyhow!("Failed to fetch LTP for {}: {}", symbol, response.status()));
    }

    let kite_response: KiteResponse<LtpResponse> = response.json().await?;
    let key = format!("NFO:{}", symbol);
    
    if let Some(ltp_data) = kite_response.data.get(&key) {
        let token = ltp_data.instrument_token;
        
        // Phase 2: Use cached data with incremental updates
        let candles = get_cached_candles(kite_client, symbol, token).await?;
        
        if !candles.is_empty() {
            let processed = process_candles(candles);
            let signals = apply_strategy(&processed);
            return Ok(signals);
        }
    }
    
    Ok(Vec::new())
}

async fn get_cached_candles(kite_client: &KiteClient, symbol: &str, token: u32) -> Result<Vec<ParsedCandle>> {
    // Check if update is needed (quick read)
    let should_update = {
        let cache_map = CANDLE_CACHE.lock().unwrap();
        cache_map.get(symbol)
            .map(|cache| cache.should_update())
            .unwrap_or(true)
    };
    
    if should_update {
        // Determine fetch range
        let (from, is_initial_load) = {
            let cache_map = CANDLE_CACHE.lock().unwrap();
            let to = Utc::now();
            
            if let Some(cache) = cache_map.get(symbol) {
                if let Some(last_candle_time) = cache.last_candle_time {
                    (last_candle_time, false)
                } else {
                    (to - Duration::days(LOOKBACK_DAYS), true)
                }
            } else {
                (to - Duration::days(LOOKBACK_DAYS), true)
            }
        };
        
        // Fetch new candles (outside of lock)
        let to = Utc::now();
        let new_candles = kite_client.get_historical_data(token, from, to).await?;
        
        // Update cache (quick write)
        {
            let mut cache_map = CANDLE_CACHE.lock().unwrap();
            let cache = cache_map.entry(symbol.to_string()).or_insert_with(CandleCache::new);
            cache.update_candles(new_candles);
            
            println!("📦 Cache {} for {}: {} candles total", 
                    if is_initial_load { "initialized" } else { "updated" },
                    symbol, cache.candles.len());
        }
    }
    
    // Get cached data and append real-time candle
    let mut candles = {
        let cache_map = CANDLE_CACHE.lock().unwrap();
        let cache = cache_map.get(symbol).unwrap();
        cache.get_candles()
    };
    
    // Add current real-time candle
    if let Ok(real_time_candle) = kite_client.get_real_time_candle(symbol).await {
        candles.push(real_time_candle);
    }
    
    Ok(candles)
}

