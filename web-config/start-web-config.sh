#!/bin/bash

# BANKNIFTY Web Configuration Interface - Lightsail Startup
echo "🌐 Starting BANKNIFTY Web Configuration Interface..."

# Install Python dependencies if needed
if [ ! -f "/tmp/.web-config-deps-installed" ]; then
    echo "📦 Installing Python dependencies..."
    sudo apt-get update -y
    sudo apt-get install -y python3 python3-pip
    pip3 install flask requests
    touch /tmp/.web-config-deps-installed
fi

# Change to web-config directory
cd /home/ubuntu/web-config

# Start the web configuration server
echo "🚀 Starting web configuration server on port 8080..."
python3 server.py
