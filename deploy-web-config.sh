#!/bin/bash

# BANKNIFTY Web Configuration Interface - Lightsail Deployment Script
# This script deploys the web config interface to AWS Lightsail

set -e

# Configuration
LIGHTSAIL_IP="3.111.237.233"
LIGHTSAIL_USER="ubuntu"
KEY_PATH="/Users/mac/Documents/algo-new/single/banknifty-signals/LightsailDefaultKey-ap-south-1.pem"
REMOTE_DIR="/home/ubuntu/banknifty-signals"
WEB_CONFIG_DIR="/home/ubuntu/web-config"

echo "🚀 Deploying BANKNIFTY Web Configuration Interface to Lightsail..."
echo "=================================================="

# Check if key file exists
if [ ! -f "$KEY_PATH" ]; then
    echo "❌ SSH key not found at: $KEY_PATH"
    exit 1
fi

# Set correct permissions for SSH key
chmod 600 "$KEY_PATH"

echo "📦 Preparing deployment package..."

# Create temporary deployment directory
TEMP_DIR=$(mktemp -d)
cp -r web-config/* "$TEMP_DIR/"

# Update server.py for Lightsail paths
sed -i '' "s|BASE_DIR = Path(__file__).parent.parent|BASE_DIR = Path('/home/ubuntu/banknifty-signals')|g" "$TEMP_DIR/server.py"
sed -i '' "s|MAIN_RS_PATH = BASE_DIR / 'src' / 'main.rs'|MAIN_RS_PATH = BASE_DIR / 'src' / 'main.rs'|g" "$TEMP_DIR/server.py"
sed -i '' "s|LOG_FILE = BASE_DIR / 'banknifty.log'|LOG_FILE = BASE_DIR / 'banknifty.log'|g" "$TEMP_DIR/server.py"
sed -i '' "s|CONFIG_FILE = Path.home() / '.banknifty-config.json'|CONFIG_FILE = Path('/home/ubuntu/.banknifty-config.json')|g" "$TEMP_DIR/server.py"

# Update server to bind to all interfaces for Lightsail
sed -i '' "s|app.run(host='localhost', port=8080, debug=False)|app.run(host='0.0.0.0', port=8080, debug=False)|g" "$TEMP_DIR/server.py"

echo "🔧 Creating Lightsail-specific configuration..."

# Create systemd service file
cat > "$TEMP_DIR/banknifty-web-config.service" << 'EOF'
[Unit]
Description=BANKNIFTY Web Configuration Interface
After=network.target

[Service]
Type=simple
User=ubuntu
WorkingDirectory=/home/ubuntu/web-config
Environment=PYTHONPATH=/home/ubuntu/web-config
ExecStart=/usr/bin/python3 /home/ubuntu/web-config/server.py
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
EOF

# Create startup script for Lightsail
cat > "$TEMP_DIR/start-web-config.sh" << 'EOF'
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
EOF

chmod +x "$TEMP_DIR/start-web-config.sh"

echo "📡 Uploading files to Lightsail..."

# Create web-config directory on Lightsail
ssh -i "$KEY_PATH" "$LIGHTSAIL_USER@$LIGHTSAIL_IP" "mkdir -p $WEB_CONFIG_DIR"

# Upload web-config files
scp -i "$KEY_PATH" -r "$TEMP_DIR"/* "$LIGHTSAIL_USER@$LIGHTSAIL_IP:$WEB_CONFIG_DIR/"

echo "⚙️ Setting up service on Lightsail..."

# Install and start the systemd service
ssh -i "$KEY_PATH" "$LIGHTSAIL_USER@$LIGHTSAIL_IP" << 'REMOTE_COMMANDS'
# Install Python dependencies
sudo apt-get update -y
sudo apt-get install -y python3 python3-pip
pip3 install flask requests

# Install systemd service
sudo cp /home/ubuntu/web-config/banknifty-web-config.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable banknifty-web-config
sudo systemctl stop banknifty-web-config 2>/dev/null || true
sudo systemctl start banknifty-web-config

# Open firewall for port 8080
sudo ufw allow 8080

echo "✅ Web configuration interface installed successfully!"
echo "🌐 Access the interface at: http://3.111.237.233:8080"
REMOTE_COMMANDS

# Clean up temporary directory
rm -rf "$TEMP_DIR"

echo ""
echo "🎉 Deployment completed successfully!"
echo "=================================================="
echo "📱 Web Interface URL: http://3.111.237.233:8080"
echo "🔧 Service Commands:"
echo "   Start:   sudo systemctl start banknifty-web-config"
echo "   Stop:    sudo systemctl stop banknifty-web-config"
echo "   Status:  sudo systemctl status banknifty-web-config"
echo "   Logs:    sudo journalctl -u banknifty-web-config -f"
echo ""
echo "🔗 SSH into Lightsail:"
echo "   ssh -i \"$KEY_PATH\" ubuntu@3.111.237.233"
echo ""