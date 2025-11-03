# AWS Lightsail Deployment Guide

*Simple deployment guide for BANKNIFTY trading system testing*

## 1. Deployment Steps

### 1.1 Create Lightsail Instance
```bash
# Login to AWS Lightsail Console: https://lightsail.aws.amazon.com/

# Create Instance:
# - Platform: Linux/Unix
# - Blueprint: Ubuntu 20.04 LTS
# - Instance Plan: $5/month (1 GB RAM, 1 vCPU, 40 GB SSD)
# - Instance Name: banknifty-trading
# - Region: Mumbai (ap-south-1a)
```

### 1.2 Configure Access
```bash
# In Lightsail Console:
# 1. Create Static IP (free) and attach to instance
# 2. Download SSH key pair
# 3. Connect using browser SSH or: ssh -i key.pem ubuntu@static-ip
```

## 2. Setup Application Steps

### 2.1 Install Dependencies
```bash
# Update system
sudo apt update

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env

# Install build dependencies
sudo apt install -y build-essential pkg-config libssl-dev git
```

### 2.2 Deploy Application
```bash
# Setup GitHub deploy key or use HTTPS
cd /home/ubuntu
git clone https://github.com/your-username/banknifty-signals.git
cd banknifty-signals

# Create environment file
cp .env.example .env  # if exists, or create new
nano .env

# Add your credentials:
# ZERODHA_API_KEY=your_api_key_here
# ZERODHA_API_SECRET=your_api_secret_here
# ZERODHA_ACCESS_TOKEN=will_update_daily
# ENVIRONMENT=production

# Build application
cargo build --release

# Test run
cargo run --release --bin signal_generator
```

### 2.3 Setup Systemd Service
```bash
# Create service file
sudo nano /etc/systemd/system/trading.service

# Add the following content:
```

```ini
[Unit]
Description=BANKNIFTY Trading Signal Generator
After=network.target

[Service]
Type=simple
User=ubuntu
WorkingDirectory=/home/ubuntu/banknifty-signals
Environment=RUST_LOG=info
ExecStart=/home/ubuntu/banknifty-signals/target/release/signal_generator
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
```

```bash
# Enable and start service
sudo systemctl daemon-reload
sudo systemctl enable trading.service
sudo systemctl start trading.service

# Check status
sudo systemctl status trading.service
```

### 2.4 Setup Cron for Scheduled Execution
```bash
# Edit crontab
crontab -e

# Add entry for market hours (9:15 AM to 3:30 PM IST, every 5 minutes):
# Run signal generator every 5 minutes during market hours
*/5 9-15 * * 1-5 cd /home/ubuntu/banknifty-signals && /home/ubuntu/.cargo/bin/cargo run --release --bin signal_generator >> /home/ubuntu/trading.log 2>&1

# Add entry to stop after market hours:
35 15 * * 1-5 sudo systemctl stop trading.service
```

### 2.5 Setup Log Rotation
```bash
# Create logrotate config
sudo nano /etc/logrotate.d/trading

# Add configuration:
```

```
/home/ubuntu/trading.log {
    daily
    rotate 7
    compress
    missingok
    notifempty
    create 644 ubuntu ubuntu
}
```

## 3. Debug Steps for Any Issues

### 3.1 Check Service Status
```bash
# Check if service is running
sudo systemctl status trading.service

# View recent logs
sudo journalctl -u trading.service -f

# View last 100 lines
sudo journalctl -u trading.service -n 100
```

### 3.2 Check Application Logs
```bash
# View trading logs
tail -f /home/ubuntu/trading.log

# View last 50 lines
tail -n 50 /home/ubuntu/trading.log

# Search for errors
grep -i error /home/ubuntu/trading.log
grep -i panic /home/ubuntu/trading.log
```

### 3.3 Debug Network Issues
```bash
# Test internet connectivity
ping google.com

# Test Zerodha API connectivity
curl -v https://api.kite.trade/

# Check open ports
sudo netstat -tulpn

# Check DNS resolution
nslookup api.kite.trade
```

### 3.4 Debug Environment Issues
```bash
# Check environment variables
env | grep ZERODHA

# Verify .env file
cat /home/ubuntu/banknifty-signals/.env

# Test Rust compilation
cd /home/ubuntu/banknifty-signals
cargo check

# Test with debug mode
RUST_LOG=debug cargo run --bin signal_generator
```

### 3.5 Debug Permission Issues
```bash
# Check file permissions
ls -la /home/ubuntu/banknifty-signals/

# Fix permissions if needed
sudo chown -R ubuntu:ubuntu /home/ubuntu/banknifty-signals/
chmod +x /home/ubuntu/banknifty-signals/target/release/signal_generator
```

### 3.6 Debug Memory/CPU Issues
```bash
# Check system resources
top
htop  # if installed: sudo apt install htop

# Check disk space
df -h

# Check memory usage
free -h

# Monitor process
ps aux | grep signal_generator
```

### 3.7 Common Error Solutions

#### Compilation Errors
```bash
# Update Rust
rustup update

# Clean and rebuild
cargo clean
cargo build --release
```

#### Token Errors
```bash
# Verify token format (should be 32 characters)
echo $ZERODHA_ACCESS_TOKEN | wc -c

# Test token manually
curl -H "Authorization: token api_key:access_token" https://api.kite.trade/user/profile
```

#### Service Restart Issues
```bash
# Force stop service
sudo systemctl stop trading.service
sudo pkill -f signal_generator

# Restart service
sudo systemctl start trading.service
```

## 4. Daily Access Token Update Steps

### 4.1 Get New Token from Zerodha (2 minutes)
```bash
# 1. Login to Zerodha Developer Console
# Visit: https://developers.kite.trade/apps

# 2. Navigate to your app
# Click on your registered app name

# 3. Generate new session
# Click "Generate Session" or similar button
# Complete 2FA if prompted

# 4. Copy Access Token
# Copy the generated access_token (32 character string)
```

### 4.2 Update Token on Server (1 minute)

#### Method 1: SSH and Edit
```bash
# SSH into server
ssh ubuntu@your-static-ip

# Edit environment file
nano /home/ubuntu/banknifty-signals/.env

# Update ZERODHA_ACCESS_TOKEN line:
# ZERODHA_ACCESS_TOKEN=your_new_32_char_token_here

# Save and exit (Ctrl+X, Y, Enter)

# Restart service to use new token
sudo systemctl restart trading.service

# Verify service started
sudo systemctl status trading.service
```

#### Method 2: One-Line Update (Advanced)
```bash
# SSH and update in one command
ssh ubuntu@your-static-ip "sed -i 's/ZERODHA_ACCESS_TOKEN=.*/ZERODHA_ACCESS_TOKEN=your_new_token/' /home/ubuntu/banknifty-signals/.env && sudo systemctl restart trading.service"
```

#### Method 3: Create Update Script
```bash
# Create update script on server
nano /home/ubuntu/update_token.sh

# Add content:
```

```bash
#!/bin/bash
if [ "$1" = "" ]; then
    echo "Usage: ./update_token.sh <new_access_token>"
    exit 1
fi

NEW_TOKEN=$1
ENV_FILE="/home/ubuntu/banknifty-signals/.env"

# Backup current env
cp $ENV_FILE ${ENV_FILE}.backup

# Update token
sed -i "s/ZERODHA_ACCESS_TOKEN=.*/ZERODHA_ACCESS_TOKEN=$NEW_TOKEN/" $ENV_FILE

# Restart service
sudo systemctl restart trading.service

# Check status
echo "Service status:"
sudo systemctl status trading.service --no-pager

echo "Token updated successfully!"
```

```bash
# Make executable
chmod +x /home/ubuntu/update_token.sh

# Usage daily:
ssh ubuntu@your-static-ip "/home/ubuntu/update_token.sh your_new_token_here"
```

### 4.3 Verify Token Update
```bash
# Check if service is running with new token
sudo systemctl status trading.service

# Check recent logs for successful authentication
sudo journalctl -u trading.service -n 20

# Test manual run
cd /home/ubuntu/banknifty-signals
RUST_LOG=info cargo run --release --bin signal_generator
```

### 4.4 Email Notifications Setup
```bash
# Install mail utility
sudo apt install -y mailutils

# Configure with Gmail SMTP
sudo nano /etc/postfix/main.cf

# Add these lines:
relayhost = [smtp.gmail.com]:587
smtp_sasl_auth_enable = yes
smtp_sasl_password_maps = hash:/etc/postfix/sasl_passwd
smtp_sasl_security_options = noanonymous
smtp_tls_security_level = encrypt

# Create password file
sudo nano /etc/postfix/sasl_passwd
# Add: [smtp.gmail.com]:587 your-email@gmail.com:your-app-password

# Secure and apply
sudo chmod 600 /etc/postfix/sasl_passwd
sudo postmap /etc/postfix/sasl_passwd
sudo systemctl restart postfix
```

### 4.5 Email Notification Scripts
```bash
# Create notification script
nano ~/send_notification.sh

#!/bin/bash
EMAIL="your-email@gmail.com"
SUBJECT="$1"
MESSAGE="$2"

echo "$MESSAGE" | mail -s "$SUBJECT" "$EMAIL"

# Make executable
chmod +x ~/send_notification.sh

# Test email
./send_notification.sh "Test" "Trading system notification test"
```

### 4.6 Token Validation with Email
```bash
# Enhanced token update script with email
nano ~/update_token_with_email.sh

#!/bin/bash
if [ "$1" = "" ]; then
    echo "Usage: ./update_token_with_email.sh <new_access_token>"
    exit 1
fi

NEW_TOKEN=$1
ENV_FILE="/home/ubuntu/banknifty-signals/.env"
EMAIL_SCRIPT="/home/ubuntu/send_notification.sh"

# Update token
sed -i "s/ZERODHA_ACCESS_TOKEN=.*/ZERODHA_ACCESS_TOKEN=$NEW_TOKEN/" $ENV_FILE

# Test token validity
cd /home/ubuntu/banknifty-signals
if timeout 30 cargo run --release --bin signal_generator > /tmp/token_test.log 2>&1; then
    # Success
    sudo systemctl restart trading.service
    $EMAIL_SCRIPT "✅ Token Updated Successfully" "$(cat <<EOF
BANKNIFTY Trading System

✅ Access token updated and validated successfully
✅ Trading service restarted
⏰ Time: $(date)
🔄 Token will expire in 24 hours

Next update needed: $(date -d '+1 day' '+%Y-%m-%d 8:30 AM')
EOF
)"
    echo "✅ Token updated successfully - email sent"
else
    # Failed
    $EMAIL_SCRIPT "❌ Token Validation Failed" "$(cat <<EOF
BANKNIFTY Trading System - ERROR

❌ Access token validation failed
⚠️  Trading service NOT restarted
⏰ Time: $(date)

Error details:
$(cat /tmp/token_test.log)

Please check token and try again.
EOF
)"
    echo "❌ Token validation failed - error email sent"
fi

# Make executable
chmod +x ~/update_token_with_email.sh
```

### 4.7 Signal Generation Notifications
```bash
# Modify signal generator to send emails
# Add to your Rust code or create wrapper script:
nano ~/signal_wrapper.sh

#!/bin/bash
cd /home/ubuntu/banknifty-signals
LOG_FILE="/tmp/signal_$(date +%Y%m%d_%H%M).log"

# Run signal generator
if RUST_LOG=info cargo run --release --bin signal_generator > $LOG_FILE 2>&1; then
    # Check if signal was generated
    if grep -q "Signal generated" $LOG_FILE; then
        SIGNAL_TYPE=$(grep "Signal generated" $LOG_FILE | tail -1)
        ~/send_notification.sh "📊 Signal Generated" "$(cat <<EOF
BANKNIFTY Signal Alert

📊 $SIGNAL_TYPE
⏰ Time: $(date)
💹 Market: Active

Signal details in logs.
EOF
)"
    fi
    
    # Check for errors
    if grep -qi "error\|failed\|panic" $LOG_FILE; then
        ~/send_notification.sh "⚠️ Signal Generation Warning" "$(cat <<EOF
BANKNIFTY Trading System

⚠️ Warning detected during signal generation
⏰ Time: $(date)

Check logs for details:
$(grep -i "error\|failed" $LOG_FILE | head -3)
EOF
)"
    fi
else
    # Complete failure
    ~/send_notification.sh "❌ Signal Generation Failed" "$(cat <<EOF
BANKNIFTY Trading System - CRITICAL

❌ Signal generation completely failed
⏰ Time: $(date)
🚨 Immediate attention required

Error details:
$(tail -10 $LOG_FILE)
EOF
)"
fi

# Make executable
chmod +x ~/signal_wrapper.sh
```

### 4.8 Update Cron for Email Notifications
```bash
# Update crontab to use wrapper script
crontab -e

# Replace signal generator line with:
*/5 9-15 * * 1-5 /home/ubuntu/signal_wrapper.sh

# Add daily health check:
0 9 * * 1-5 ~/send_notification.sh "🚀 Trading Day Started" "BANKNIFTY system active - monitoring for signals"
35 15 * * 1-5 ~/send_notification.sh "📊 Trading Day Complete" "BANKNIFTY market closed - system in standby"
```

### 4.9 Daily Usage
```bash
# Update token with automatic email confirmation:
./update_token_with_email.sh your_new_32_char_token

# You'll receive emails for:
# ✅ Successful token update
# ❌ Token validation failure  
# 📊 Each signal generated
# ⚠️ Any warnings or errors
# 🚀 Daily trading start/stop
```

## Quick Reference Commands

### Daily Commands
```bash
# SSH into server
ssh ubuntu@your-static-ip

# Update token
./update_token.sh your_new_token

# Check status
sudo systemctl status trading.service

# View logs
tail -f /home/ubuntu/trading.log
```

### Emergency Commands
```bash
# Stop trading
sudo systemctl stop trading.service

# Start trading
sudo systemctl start trading.service

# Restart everything
sudo systemctl restart trading.service

# Emergency stop all
sudo pkill -f signal_generator
```

### Monitoring Commands
```bash
# System health
top
df -h
free -h

# Service health
sudo systemctl status trading.service
sudo journalctl -u trading.service -f

# Application logs
tail -f /home/ubuntu/trading.log
```

---

## Cost Summary
- **Lightsail Instance**: $5/month
- **Static IP**: Free (included)
- **Data Transfer**: 1 TB free/month
- **Total**: $5/month for testing

## Support
- **Lightsail Documentation**: https://lightsail.aws.amazon.com/ls/docs/
- **Emergency**: Stop service immediately if issues occur
- **Backup Plan**: Switch back to local system if needed

---

*Last Updated: November 3, 2025*
*Version: 1.0 - Lightsail Testing Deployment*