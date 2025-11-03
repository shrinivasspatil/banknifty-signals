#!/bin/bash

# BANKNIFTY Automated Trading System - ONE CLICK START
# This script ensures everything is up and running for live trading

echo "🚀 STARTING BANKNIFTY AUTOMATED TRADING SYSTEM"
echo "=================================================================="

# Build the application in release mode for optimal performance
echo "📦 Building optimized release version..."
cargo build --release

# Check if build was successful
if [ $? -ne 0 ]; then
    echo "❌ BUILD FAILED - EXITING"
    exit 1
fi

echo "✅ Build completed successfully"

# Create logs directory if it doesn't exist
mkdir -p logs

# Get current date for log filename
LOG_FILE="logs/trading_$(date +%Y%m%d_%H%M%S).log"

echo "📊 Starting live trading monitor..."
echo "📝 Logs will be saved to: $LOG_FILE"
echo "🕒 System will run continuously during market hours"
echo "=================================================================="

# Start the trading system in monitor mode with logging
RUST_LOG=info nohup ./target/release/signal_generator monitor > "$LOG_FILE" 2>&1 &

# Get the process ID
PID=$!

echo "✅ Trading system started successfully!"
echo "🔢 Process ID: $PID"
echo "📊 Status: LIVE TRADING ACTIVE"
echo "📝 Log file: $LOG_FILE"
echo ""
echo "🎯 TRADING SYSTEM IS NOW RUNNING"
echo "   - Monitoring every 5 minutes (9:15, 9:20, 9:25...)"
echo "   - Auto-executing trades when signals detected"
echo "   - Real-time position monitoring active"
echo ""
echo "📋 Commands:"
echo "   View live logs: tail -f $LOG_FILE"
echo "   Check status:   ps aux | grep signal_generator"
echo "   Stop trading:   pkill signal_generator"
echo ""
echo "=================================================================="
echo "🟢 TRADING SYSTEM IS LIVE AND READY"
echo "=================================================================="

# Save PID for easy management
echo $PID > trading.pid
echo "📁 Process ID saved to trading.pid"