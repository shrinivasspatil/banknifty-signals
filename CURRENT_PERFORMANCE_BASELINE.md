# BANKNIFTY Signal Generator - Current Performance Baseline

## Performance Measurement Date: 2025-11-05

### Current Architecture Performance Metrics

**Signal Generation Timeline (14:00:00 IST Cycle):**
```
14:00:00 - Cycle Start
14:00:02 - Signal matching completed (2 seconds)
14:00:03 - Spot price fetched + Option symbol calculated (3 seconds)  
14:00:03 - Order placed successfully (3 seconds total)
14:00:04 - Trade monitoring started (4 seconds total)
```

### Detailed Performance Breakdown

**1. Signal Generation Phase:**
- **Duration**: 2 seconds (14:00:00 → 14:00:02)
- **Process**: 
  - BANKNIFTY25DECFUT: 3 signals generated
  - BANKNIFTY26JANFUT: 7 signals generated
  - Total: 10 signals (2 matching current time)
- **Bottlenecks**: Sequential processing of symbols

**2. Trade Execution Phase:**
- **Signal Match Detection**: Instant (14:00:02)
- **Spot Price Fetch**: 1 second (₹57827.05)
- **Option Symbol Calculation**: Instant (BANKNIFTY25NOV57800PE)
- **Order Placement**: 1 second
- **Total Execution Time**: 2 seconds

**3. Trade Monitoring Setup:**
- **Monitoring Start**: 1 second after order
- **Entry Price**: ₹517.90
- **Target**: ₹527.90 (+₹10)
- **Stoploss**: ₹507.90 (-₹10)
- **Monitoring Frequency**: 30-second intervals

### Current Performance Summary

| **Metric** | **Current Performance** | **Target Performance** |
|------------|------------------------|------------------------|
| Signal Generation | 2000ms | 300ms |
| Trade Execution | 2000ms | 100ms |
| **Total Latency** | **4000ms** | **400ms** |
| Signal Count | 10 signals/cycle | Maintain |
| Accuracy | 2/10 matching | Maintain |

### Memory & CPU Usage
- **Binary Size**: 3.54MB
- **Memory Usage**: 11.5MB RAM
- **CPU Usage**: 0.0% (idle between cycles)
- **Cycle Completion**: 106ms (on Lightsail)

### API Call Analysis

**Current API Calls per Cycle:**
1. LTP fetch for BANKNIFTY25DECFUT (~200ms)
2. Historical data for BANKNIFTY25DECFUT (~300ms)
3. LTP fetch for BANKNIFTY26JANFUT (~200ms)
4. Historical data for BANKNIFTY26JANFUT (~300ms)
5. Spot price fetch for execution (~200ms)
6. Order placement (~300ms)

**Total API Time**: ~1500ms out of 4000ms total

### Bottleneck Identification

**Primary Bottlenecks:**
1. **Sequential Symbol Processing**: 2 symbols × 500ms = 1000ms
2. **Full Historical Data Fetch**: 8 days × 2 symbols = 600ms
3. **Trade Execution Steps**: Spot fetch + order placement = 500ms

**Secondary Bottlenecks:**
1. **No connection pooling optimization**
2. **No data caching between cycles**
3. **No concurrent processing**

### Network Latency Analysis
- **Local to Kite API**: ~50-100ms per call
- **API Response Time**: 150-250ms per call
- **Connection Setup**: Included in reqwest client

---

## Implementation Strategy - Phase by Phase

### Phase 1: Concurrent Signal Processing
**Target**: Reduce 2000ms → 800ms signal generation

**Implementation Plan:**
```rust
// Replace sequential loop with concurrent processing
let futures: Vec<_> = symbols.iter()
    .map(|symbol| fetch_and_process_symbol(&kite_client, symbol))
    .collect();
let results = futures::future::join_all(futures).await;
```

**Expected Gain**: 50% reduction in signal generation time

### Phase 2: Historical Data Caching  
**Target**: Reduce API calls from 600ms → 50ms

**Implementation Plan:**
```rust
struct CandleCache {
    symbol_data: HashMap<String, VecDeque<ParsedCandle>>,
    last_update: HashMap<String, DateTime<Utc>>,
}
```

**Expected Gain**: 90% reduction in data fetch time

### Phase 3: WebSocket Integration
**Target**: Real-time price feeds (0ms spot price fetch)

**Implementation Plan:**
```rust
struct WebSocketManager {
    live_prices: Arc<Mutex<HashMap<String, f64>>>,
    order_updates: mpsc::Receiver<OrderUpdate>,
}
```

**Expected Gain**: Eliminate spot price fetch latency

### Phase 4: Optimized Trade Execution
**Target**: Pre-calculated execution pipeline

**Implementation Plan:**
```rust
struct PrecomputedExecution {
    atm_strikes: HashMap<String, u32>,
    option_symbols: HashMap<String, String>,
    execution_ready: bool,
}
```

**Expected Gain**: 80% reduction in execution time

---

## Success Metrics

**Performance Targets:**
- [x] **Baseline Measured**: 4000ms total latency
- [ ] **Phase 1 Complete**: 3000ms total latency (25% improvement)
- [ ] **Phase 2 Complete**: 2000ms total latency (50% improvement)  
- [ ] **Phase 3 Complete**: 1000ms total latency (75% improvement)
- [ ] **Phase 4 Complete**: 400ms total latency (90% improvement)

**Quality Assurance:**
- Maintain signal accuracy (2/10 matching ratio)
- Preserve all 10 signals generation
- Keep memory usage under 15MB
- Ensure sub-second cycle completion on Lightsail

---

## Next Steps

1. **Start Phase 1**: Implement concurrent signal processing
2. **Benchmark**: Measure performance after each phase
3. **Document**: Update this baseline with new metrics
4. **Deploy**: Test on Lightsail environment
5. **Validate**: Ensure trading accuracy maintained

**Implementation Priority**: Phase 1 → Phase 2 → Phase 3 → Phase 4