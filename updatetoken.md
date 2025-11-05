# Access Token Update Instructions

## Quick Method: Manual SSH Update

### 1. Update BANKNIFTY Instance

```bash
# Connect to BANKNIFTY instance
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@3.111.237.233

# Update token in main.rs (replace 0cNRHeHZ652EzROh2DDapZY3kpSUyH43)
sed -i 's/const ACCESS_TOKEN: &str = ".*";/const ACCESS_TOKEN: \&str = "0cNRHeHZ652EzROh2DDapZY3kpSUyH43";/' /home/ubuntu/banknifty-signals/src/main.rs

# Update token in weekly.rs
sed -i 's/access_token: ".*"\.to_string()/access_token: "0cNRHeHZ652EzROh2DDapZY3kpSUyH43".to_string()/' /home/ubuntu/banknifty-signals/src/weekly.rs

# Stop service, rebuild, and restart
sudo systemctl stop trading.service
cd /home/ubuntu/banknifty-signals
~/.cargo/bin/cargo build --release
sudo systemctl start trading.service

# Verify service is running
sudo systemctl status trading.service --no-pager
```

### 2. Update NIFTY Instance

```bash
# Connect to NIFTY instance
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@13.204.130.104

# Update token in main.rs (replace 0cNRHeHZ652EzROh2DDapZY3kpSUyH43)
sed -i 's/const ACCESS_TOKEN: &str = ".*";/const ACCESS_TOKEN: \&str = "0cNRHeHZ652EzROh2DDapZY3kpSUyH43";/' /home/ubuntu/nifty-signals/src/main.rs

# Update token in weekly.rs
sed -i 's/access_token: ".*"\.to_string()/access_token: "0cNRHeHZ652EzROh2DDapZY3kpSUyH43".to_string()/' /home/ubuntu/nifty-signals/src/weekly.rs

# Stop service, rebuild, and restart
sudo systemctl stop nifty-trading.service
cd /home/ubuntu/nifty-signals
~/.cargo/bin/cargo build --release
sudo systemctl start nifty-trading.service

# Verify service is running
sudo systemctl status nifty-trading.service --no-pager
```

## Current Instance IPs

- **BANKNIFTY**: 3.111.237.233
- **NIFTY**: 13.204.130.104

## Test Connection

After updating both instances, test with:

```bash
# Test BANKNIFTY
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@3.111.237.233 "cd /home/ubuntu/banknifty-signals && timeout 30 ./target/release/signal_generator generate | grep -E '(403|BACKTEST)'"

# Test NIFTY
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@13.204.130.104 "cd /home/ubuntu/nifty-signals && timeout 30 ./target/release/nifty_signal_generator generate | grep -E '(403|BACKTEST)'"
```

**Expected Output**:

- ✅ "BACKTEST COMPLETE" = Token working
- ❌ "403 Forbidden" = Token invalid

## All-in-One Script

Replace `0cNRHeHZ652EzROh2DDapZY3kpSUyH43` with your actual token:

```bash
NEW_TOKEN="0cNRHeHZ652EzROh2DDapZY3kpSUyH43"

# Update BANKNIFTY
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@3.111.237.233 "
  sed -i 's/const ACCESS_TOKEN: &str = \".*\";/const ACCESS_TOKEN: \\&str = \"$NEW_TOKEN\";/' /home/ubuntu/banknifty-signals/src/main.rs
  sed -i 's/access_token: \".*\"\.to_string()/access_token: \"$NEW_TOKEN\".to_string()/' /home/ubuntu/banknifty-signals/src/weekly.rs
  sudo systemctl stop trading.service
  cd /home/ubuntu/banknifty-signals && ~/.cargo/bin/cargo build --release
  sudo systemctl start trading.service
"

# Update NIFTY
ssh -i "LightsailDefaultKey-ap-south-1.pem" ubuntu@13.204.130.104 "
  sed -i 's/const ACCESS_TOKEN: &str = \".*\";/const ACCESS_TOKEN: \\&str = \"$NEW_TOKEN\";/' /home/ubuntu/nifty-signals/src/main.rs
  sed -i 's/access_token: \".*\"\.to_string()/access_token: \"$NEW_TOKEN\".to_string()/' /home/ubuntu/nifty-signals/src/weekly.rs
  sudo systemctl stop nifty-trading.service
  cd /home/ubuntu/nifty-signals && ~/.cargo/bin/cargo build --release
  sudo systemctl start nifty-trading.service
"

echo "Token update complete!"
```

## Important Notes

1. **Always update both instances** - BANKNIFTY and NIFTY
2. **Stop service before rebuild** - Prevents binary conflicts
3. **Start service after rebuild** - Begins using new token
4. **Test connection** - Verify token is working
5. **Do this before market open** - Usually by 9:00 AM IST

## Troubleshooting

- If service fails to start: Check logs with `journalctl -u trading.service -f`
- If 403 errors persist: Double-check token was updated correctly
- If build fails: Check Rust/Cargo installation with `which cargo`
