#!/bin/bash

# STOP BANKNIFTY Trading System

echo "🛑 STOPPING BANKNIFTY TRADING SYSTEM"
echo "======================================"

# Kill the trading process
pkill signal_generator

# Check if PID file exists and kill that specific process
if [ -f trading.pid ]; then
    PID=$(cat trading.pid)
    kill $PID 2>/dev/null
    rm trading.pid
    echo "✅ Stopped trading process (PID: $PID)"
else
    echo "✅ Trading system stopped"
fi

echo "🔴 TRADING SYSTEM IS NOW OFFLINE"
echo "======================================"