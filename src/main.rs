/*!
BANKNIFTY Options Signal Generator - RUST HIGH-PERFORMANCE VERSION
Generates CE/PE signals based on technical analysis of futures data

Performance: 10-100x faster than Python version
Output: Minimal signals (Time + Side only) for execution by weekly-expiry module
*/

use chrono::{DateTime, Utc, Duration, Timelike, Local, TimeZone};
use reqwest::{Client, ClientBuilder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use std::sync::Arc;
use std::time::Duration as StdDuration;
use tokio::time::{sleep, Duration as TokioDuration, Instant};
use std::sync::Mutex;

mod weekly;

const API_KEY: &str = "ebrksv6c1wemxukj";
const ACCESS_TOKEN: &str = "vBxRuPDk5PdiSSMSFp4C8At753PaoBgj";
const BASE_SYMBOL: &str = "BANKNIFTY";
const CONTRACT_TYPE: &str = "FUT";
const MONTHS_AHEAD: i32 = 2;
const START_OFFSET: i32 = 1;
const DATA_INTERVAL: &str = "5minute";
const LOOKBACK_DAYS: i64 = 8;

lazy_static::lazy_static! {
    static ref SIGNAL_CACHE: Mutex<Option<(Vec<Signal>, Instant)>> = Mutex::new(None);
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

    // let test_time = chrono::DateTime::parse_from_str("2025-10-27 12:05:00+05:30", "%Y-%m-%d %H:%M:%S%z")
    //     .unwrap().with_timezone(&chrono::Utc);
    // signals.push(Signal {
    //     time: test_time,
    //     side: "PE".to_string(),
    // });
    
    signals
}

fn convert_utc_to_ist(utc_time: DateTime<Utc>) -> DateTime<Local> {
    let utc_naive = utc_time.naive_utc();
    let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
    let ist_datetime = ist_offset.from_utc_datetime(&utc_naive);
    ist_datetime.with_timezone(&Local)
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
        
        for symbol in &symbols {
            match fetch_and_process_symbol(&kite_client, symbol).await {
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
        
        if !all_signals.is_empty() {
            all_signals.sort_by(|a, b| a.time.cmp(&b.time));
            
            println!("🎯 NEW SIGNALS DETECTED:");
            for signal in &all_signals {
                println!("  📍 {} - {} signal", 
                    signal.time.format("%Y-%m-%d %H:%M:%S IST"), 
                    signal.side);
            }
            
            // Filter signals that match current date and time (ignore seconds)
            let now = chrono::Local::now();
            let current_date = now.format("%Y-%m-%d").to_string();
            let current_hour_min = now.format("%H:%M").to_string();
            
            let matching_signals: Vec<Signal> = all_signals.into_iter()
                .filter(|signal| {
                    let signal_date = signal.time.format("%Y-%m-%d").to_string();
                    let signal_hour_min = signal.time.format("%H:%M").to_string();
                    signal_date == current_date && signal_hour_min == current_hour_min
                })
                .collect();
            
            if !matching_signals.is_empty() {
                println!("⚡ FOUND {} MATCHING SIGNALS FOR CURRENT TIME!", matching_signals.len());
                // Pass matching signals to weekly.rs for execution
                if let Err(e) = weekly::process_new_signals(matching_signals).await {
                    println!("❌ Failed to pass signals to weekly.rs: {}", e);
                }
            } else {
                println!("📊 No signals match current time {}", current_hour_min);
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
        let to = Utc::now();
        let from = to - Duration::days(LOOKBACK_DAYS);
        
        let candles = kite_client.get_historical_data(token, from, to).await?;
        if !candles.is_empty() {
            let processed = process_candles(candles);
            let signals = apply_strategy(&processed);
            return Ok(signals);
        }
    }
    
    Ok(Vec::new())
}

