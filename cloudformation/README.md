# CloudFormation Deployment Guide

## Quick Start

1. **Update parameters.json with your details:**
   ```bash
   nano cloudformation/parameters.json
   ```
   - Add your GitHub repo URL
   - Add Zerodha API credentials
   - Add your email and Gmail app password

2. **Deploy everything:**
   ```bash
   ./deploy.sh
   ```

3. **Update access token:**
   ```bash
   ssh -i banknifty-key.pem ubuntu@<static-ip>
   ./update_token_with_email.sh <your_token>
   ```

## What Gets Deployed

- **Lightsail Instance**: $5/month Ubuntu 20.04 
- **Static IP**: Free static IP address
- **SSH Key Pair**: For secure access
- **Trading Application**: Fully configured and ready
- **Email Notifications**: Gmail SMTP configured
- **Cron Jobs**: Signal generation every 5 minutes
- **Systemd Service**: Auto-restart on failure

## Files Created

- `lightsail-infrastructure.yaml` - CloudFormation template
- `parameters.json` - Deployment parameters
- `deploy.sh` - One-click deployment script
- `README.md` - This guide

## Cost

- **Lightsail Instance**: $5/month
- **Static IP**: Free
- **Data Transfer**: 1TB free/month
- **Total**: $5/month

## Support

If deployment fails, check:
1. AWS CLI configured: `aws configure`
2. Correct region: `ap-south-1`
3. Valid parameters in `parameters.json`
4. GitHub repo is public or SSH key configured