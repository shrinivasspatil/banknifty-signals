#!/bin/bash

# BANKNIFTY Trading System - AWS Lightsail Deployment Script
# This script deploys the entire trading system using CloudFormation

set -e  # Exit on any error

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Configuration
STACK_NAME="banknifty-trading-stack"
TEMPLATE_FILE="cloudformation/lightsail-infrastructure.yaml"
PARAMETERS_FILE="cloudformation/parameters.json"
REGION="ap-south-1"

# Functions
print_header() {
    echo -e "${BLUE}================================${NC}"
    echo -e "${BLUE} BANKNIFTY Trading Deployment${NC}"
    echo -e "${BLUE}================================${NC}"
    echo ""
}

print_step() {
    echo -e "${YELLOW}🔄 $1${NC}"
}

print_success() {
    echo -e "${GREEN}✅ $1${NC}"
}

print_error() {
    echo -e "${RED}❌ $1${NC}"
}

check_requirements() {
    print_step "Checking requirements..."
    
    # Check AWS CLI
    if ! command -v aws &> /dev/null; then
        print_error "AWS CLI is not installed. Please install it first."
        echo "Visit: https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html"
        exit 1
    fi
    
    # Check AWS credentials
    if ! aws sts get-caller-identity &> /dev/null; then
        print_error "AWS credentials not configured. Run 'aws configure' first."
        exit 1
    fi
    
    # Check template file
    if [ ! -f "$TEMPLATE_FILE" ]; then
        print_error "Template file not found: $TEMPLATE_FILE"
        exit 1
    fi
    
    # Check parameters file
    if [ ! -f "$PARAMETERS_FILE" ]; then
        print_error "Parameters file not found: $PARAMETERS_FILE"
        exit 1
    fi
    
    print_success "All requirements met"
}

validate_template() {
    print_step "Validating CloudFormation template..."
    
    if aws cloudformation validate-template \
        --template-body file://$TEMPLATE_FILE \
        --region $REGION > /dev/null; then
        print_success "Template validation passed"
    else
        print_error "Template validation failed"
        exit 1
    fi
}

check_stack_exists() {
    aws cloudformation describe-stacks \
        --stack-name $STACK_NAME \
        --region $REGION > /dev/null 2>&1
}

deploy_stack() {
    print_step "Deploying CloudFormation stack..."
    
    # Check if stack exists
    if check_stack_exists; then
        print_step "Stack exists. Updating..."
        OPERATION="update-stack"
    else
        print_step "Creating new stack..."
        OPERATION="create-stack"
    fi
    
    # Deploy stack
    aws cloudformation $OPERATION \
        --stack-name $STACK_NAME \
        --template-body file://$TEMPLATE_FILE \
        --parameters file://$PARAMETERS_FILE \
        --region $REGION \
        --capabilities CAPABILITY_IAM
    
    print_step "Waiting for stack deployment to complete..."
    
    if [ "$OPERATION" = "create-stack" ]; then
        aws cloudformation wait stack-create-complete \
            --stack-name $STACK_NAME \
            --region $REGION
    else
        aws cloudformation wait stack-update-complete \
            --stack-name $STACK_NAME \
            --region $REGION
    fi
    
    print_success "Stack deployment completed"
}

get_outputs() {
    print_step "Retrieving deployment outputs..."
    
    OUTPUTS=$(aws cloudformation describe-stacks \
        --stack-name $STACK_NAME \
        --region $REGION \
        --query 'Stacks[0].Outputs' \
        --output table)
    
    echo "$OUTPUTS"
    
    # Get specific outputs
    STATIC_IP=$(aws cloudformation describe-stacks \
        --stack-name $STACK_NAME \
        --region $REGION \
        --query 'Stacks[0].Outputs[?OutputKey==`StaticIpAddress`].OutputValue' \
        --output text)
    
    INSTANCE_NAME=$(aws cloudformation describe-stacks \
        --stack-name $STACK_NAME \
        --region $REGION \
        --query 'Stacks[0].Outputs[?OutputKey==`InstanceName`].OutputValue' \
        --output text)
    
    echo ""
    print_success "Instance deployed successfully!"
    echo -e "${GREEN}Static IP: $STATIC_IP${NC}"
    echo -e "${GREEN}Instance Name: $INSTANCE_NAME${NC}"
}

wait_for_instance() {
    print_step "Waiting for instance to be ready (this may take 5-10 minutes)..."
    
    # Wait for instance to be running
    echo "Checking instance status..."
    for i in {1..60}; do
        STATUS=$(aws lightsail get-instance \
            --instance-name $INSTANCE_NAME \
            --region $REGION \
            --query 'instance.state.name' \
            --output text 2>/dev/null || echo "pending")
        
        if [ "$STATUS" = "running" ]; then
            print_success "Instance is running"
            break
        fi
        
        echo -n "."
        sleep 10
    done
    
    # Wait for SSH to be available
    print_step "Waiting for SSH access..."
    for i in {1..30}; do
        if ssh -o ConnectTimeout=5 -o StrictHostKeyChecking=no ubuntu@$STATIC_IP "echo 'SSH ready'" &>/dev/null; then
            print_success "SSH access available"
            break
        fi
        
        echo -n "."
        sleep 10
    done
}

download_key() {
    print_step "SSH key instructions..."
    
    echo "To download SSH key:"
    echo "1. Go to Lightsail console: https://lightsail.aws.amazon.com/"
    echo "2. Click 'Account' → 'Account' → 'SSH keys'"
    echo "3. Download the default key pair"
    echo "4. Save as lightsail-key.pem and run: chmod 600 lightsail-key.pem"
    
    print_success "SSH key download instructions provided"
}

show_next_steps() {
    echo ""
    echo -e "${BLUE}================================${NC}"
    echo -e "${BLUE} Deployment Complete!${NC}"
    echo -e "${BLUE}================================${NC}"
    echo ""
    echo -e "${GREEN}Your BANKNIFTY trading system is now deployed!${NC}"
    echo ""
    echo "📍 Instance IP: $STATIC_IP"
    echo "🔑 SSH Key: Download from Lightsail console"
    echo ""
    echo -e "${YELLOW}Next Steps:${NC}"
    echo "1. Download SSH key from Lightsail console"
    echo "2. Connect to your instance:"
    echo "   ssh -i lightsail-key.pem ubuntu@$STATIC_IP"
    echo ""
    echo "2. Update your GitHub repository URL in parameters.json (if needed)"
    echo ""
    echo "3. Update your access token:"
    echo "   ./update_token_with_email.sh <your_32_char_token>"
    echo ""
    echo "4. Check system status:"
    echo "   sudo systemctl status trading.service"
    echo "   tail -f /home/ubuntu/trading.log"
    echo ""
    echo -e "${GREEN}Email notifications are configured and ready!${NC}"
    echo "You should receive deployment confirmation email shortly."
    echo ""
    echo -e "${YELLOW}Cost: $5/month${NC}"
    echo -e "${YELLOW}Remember to update access token daily!${NC}"
}

# Main execution
main() {
    print_header
    
    # Pre-flight checks
    check_requirements
    validate_template
    
    # Deploy
    deploy_stack
    get_outputs
    
    # Post-deployment
    download_key
    wait_for_instance
    
    # Show completion info
    show_next_steps
}

# Handle interruption
trap 'echo -e "\n${RED}Deployment interrupted!${NC}"; exit 1' INT

# Run main function
main "$@"