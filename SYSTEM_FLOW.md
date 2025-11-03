# BANKNIFTY SIGNALS SYSTEM FLOW

## ✅ IMPLEMENTED SYSTEM

### main.rs (Signal Generator)

**TASK:** Generate signals using technical analysis strategy
**FREQUENCY:** Run every 5 minutes at exact intervals (9:15, 9:20, 9:25, etc.)
**PERFORMANCE:** Microsecond signal generation performance
**OUTPUT:** Direct in-memory signal passing to weekly.rs

**FLOW:**

1. Run continuously every 5 minutes at exact market intervals
2. Fetch live market data from Kite API (BANKNIFTY futures)
3. Calculate technical indicators (EMA200, RSI, MACD, ADX) in microseconds
4. Apply strategy conditions to detect CE/PE signals
5. Pass signals directly to weekly.rs in memory (no file I/O)
6. Wait for next 5-minute boundary and repeat

### weekly.rs (Trade Executor)

**TASK:** Receive and execute signals from main.rs immediately
**MATCHING:** Match signal timing with current IST market time
**EXECUTION:** Execute trades at ATM strikes for CE/PE signals
**MONITORING:** Real-time trade monitoring with WebSocket data
**MANAGEMENT:** 10-point target/stoploss with 60-minute timeout

**FLOW:**

1. Receive signals directly from main.rs via function call
2. Check if signal time matches current IST market time
3. When timing matches:
   - Calculate ATM strike from live BANKNIFTY spot price
   - Execute trade with CE/PE side from signal
   - Start real-time monitoring via WebSocket connection
4. Monitor all active trades for:
   - 10 points target (profit taking)
   - 10 points stoploss (loss limitation)
   - 60 minutes timeout (time-based exit)
5. Exit trades automatically when conditions met

## SYSTEM ARCHITECTURE

```
main.rs (Every 5 Minutes: 9:15, 9:20, 9:25...)
    ↓ (Generate Signals - Microsecond Performance)
    ↓ (Direct Memory Transfer)
    ↓
weekly.rs (Immediate Processing)
    ↓ (Check Signal Timing)
    ↓ (Execute at ATM Strike)
    ↓ (WebSocket Live Monitoring)
    ↓ (Target/Stop Management)
```

## ✅ IMPLEMENTATION STATUS

- ✅ main.rs: 5-minute interval signal generation
- ✅ weekly.rs: Direct signal processing and execution
- ✅ Direct signal passing: In-memory communication
- ✅ Performance: Microsecond signal generation achieved
- ✅ Timing: Exact IST-based signal execution
- ✅ WebSocket: Real-time trade monitoring integrated

## DEPLOYMENT & RELIABILITY

### Background Operation

The application runs as a **background service** and will continue operating even when:

- ✅ Laptop monitor goes off/sleep
- ✅ Screen lock is activated
- ✅ User is away from computer
- ✅ Terminal window is minimized

**How to run in background:**

```bash
# Start in background (continues even when monitor off)
nohup ./target/release/signal_generator monitor > trading.log 2>&1 &

# Check if running
ps aux | grep signal_generator

# View live logs
tail -f trading.log

# Stop the application
pkill signal_generator
```

### Production Deployment

```bash
# Build optimized release
cargo build --release

# Run with logging
RUST_LOG=info ./target/release/signal_generator monitor

# Background deployment
nohup RUST_LOG=info ./target/release/signal_generator monitor > logs/trading_$(date +%Y%m%d).log 2>&1 &
```

## IMPORTANT NOTES

**TIMEZONE: IST ONLY**

- ✅ main.rs: All time operations in IST (Indian Standard Time)
- ✅ weekly.rs: All time operations in IST (Indian Standard Time)
- ✅ Signal matching: IST to IST comparison only
- ✅ Market alignment: System synced with IST market hours
- ✅ No UTC conversions for signal timing

# CODING PREFERENCES

## CODE STYLE REQUIREMENTS

- NO logging statements (info!, error!, warn!)
- NO comments of any kind (// or ///)
- Clean functional code only
- No debugging information
- No explanatory text in code

## IMPLEMENTATION RULES

- Write only necessary code
- Remove all logging imports if not needed
- Keep code minimal and clean
- No verbose output or messages
