#!/bin/bash

# Daily Token Update Script for Both Trading Systems
# Usage: ./update_both_tokens.sh <access_token>

if [ "$1" = "" ]; then
    echo "Usage: ./update_both_tokens.sh <your_32_char_access_token>"
    echo ""
    echo "This script updates tokens for both:"
    echo "- BANKNIFTY (3.111.237.233)" 
    echo "- NIFTY (13.204.130.104)"
    exit 1
fi

TOKEN=$1
KEY_FILE="LightsailDefaultKey-ap-south-1.pem"

echo "🔄 Updating access tokens for both trading systems..."
echo ""

# Update BANKNIFTY
echo "📊 Updating BANKNIFTY system..."
ssh -i $KEY_FILE ubuntu@3.111.237.233 "./update_token_with_email.sh $TOKEN"
echo ""

# Update NIFTY  
echo "📈 Updating NIFTY system..."
ssh -i $KEY_FILE ubuntu@13.204.130.104 "./update_nifty_token.sh $TOKEN"
echo ""

echo "✅ Token update complete for both systems!"
echo ""
echo "📧 Check your email for confirmation notifications"
echo ""
echo "🔍 To monitor services:"
echo "BANKNIFTY: ssh -i $KEY_FILE ubuntu@3.111.237.233 'sudo systemctl status trading.service'"
echo "NIFTY:     ssh -i $KEY_FILE ubuntu@13.204.130.104 'sudo systemctl status nifty-trading.service'"