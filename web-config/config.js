// BANKNIFTY Signal Generator - Configuration Interface
class ConfigManager {
    constructor() {
        this.logStream = null;
        this.statusInterval = null;
        this.init();
    }
    
    init() {
        this.updateContractSymbols();
        this.loadCurrentConfig();
        this.setupEventListeners();
        this.startStatusMonitoring();
        console.log('ConfigManager initialized successfully');
    }
    
    updateContractSymbols() {
        const now = new Date();
        const contracts = this.generateContractSymbols(now);
        
        this.safeSetText('currentMonthSymbol', contracts.current);
        this.safeSetText('nextMonthSymbol', contracts.next);
        this.safeSetText('twoMonthsAheadSymbol', contracts.twoMonths);
    }
    
    generateContractSymbols(date) {
        const months = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 
                       'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
        
        const current = new Date(date);
        const next = new Date(date.getFullYear(), date.getMonth() + 1, 1);
        const twoMonths = new Date(date.getFullYear(), date.getMonth() + 2, 1);
        
        return {
            current: this.formatContractSymbol(current),
            next: this.formatContractSymbol(next),
            twoMonths: this.formatContractSymbol(twoMonths)
        };
    }
    
    formatContractSymbol(date) {
        const months = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 
                       'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
        
        const year = date.getFullYear().toString().slice(-2);
        const month = months[date.getMonth()];
        
        return `BANKNIFTY${year}${month}FUT`;
    }
    
    setupEventListeners() {
        // Page visibility change handling
        document.addEventListener('visibilitychange', () => {
            if (document.hidden) {
                this.stopLogStream();
            }
        });
    }
    
    startStatusMonitoring() {
        // Initial status check
        this.refreshStatus();
        
        // Auto-refresh status every 30 seconds
        this.statusInterval = setInterval(() => {
            this.refreshStatus();
        }, 30000);
    }
    
    async makeRequest(endpoint, method = 'GET', data = null) {
        try {
            const options = {
                method,
                headers: {
                    'Content-Type': 'application/json',
                }
            };
            
            if (data) {
                options.body = JSON.stringify(data);
            }
            
            const response = await fetch(`/api${endpoint}`, options);
            return await response.json();
        } catch (error) {
            console.error('Request failed:', error);
            return { success: false, error: error.message };
        }
    }
    
    async loadCurrentConfig() {
        try {
            const config = await this.makeRequest('/config');
            if (config.success) {
                this.updateConfigDisplay(config.data);
                this.populateForm(config.data);
            }
        } catch (error) {
            console.error('Failed to load config:', error);
        }
    }
    
    updateConfigDisplay(config) {
        // Safely update elements that exist
        this.safeSetText('currentApiKey', this.maskSensitive(config.api_key));
        this.safeSetText('currentAccessToken', this.maskSensitive(config.access_token));
        this.safeSetText('currentLotSize', config.lot_size);
        this.safeSetText('currentNumLots', config.num_lots);
        this.safeSetText('currentTargetPoints', config.target_points);
        this.safeSetText('currentStoplossPoints', config.stoploss_points);
        
        // Display selected contracts
        const contracts = config.selected_contracts || ['current', 'next', 'twoMonths'];
        const contractNames = contracts.map(c => {
            switch(c) {
                case 'current': return 'Current Month';
                case 'next': return 'Next Month'; 
                case 'twoMonths': return '2 Months Ahead';
                default: return c;
            }
        });
        this.safeSetText('currentContracts', contractNames.join(', '));
        
        if (config.last_updated) {
            this.safeSetText('lastUpdated', new Date(config.last_updated).toLocaleString());
        }
    }
    
    populateForm(config) {
        console.log('Populating form with:', config);
        
        // Use setTimeout to ensure DOM is ready
        setTimeout(() => {
            this.safeSetValue('apiKey', config.api_key || '');
            this.safeSetValue('apiSecret', config.api_secret || '');
            this.safeSetValue('accessToken', config.access_token || '');
            this.safeSetValue('lotSize', config.lot_size || 35);
            this.safeSetValue('numLots', config.num_lots || 2);
            this.safeSetValue('targetPoints', config.target_points || 10);
            this.safeSetValue('stoplossPoints', config.stoploss_points || 10);
            
            // Handle contract selection checkboxes
            const contracts = config.selected_contracts || ['current', 'next', 'twoMonths'];
            this.safeSetChecked('currentMonth', contracts.includes('current'));
            this.safeSetChecked('nextMonth', contracts.includes('next'));
            this.safeSetChecked('twoMonthsAhead', contracts.includes('twoMonths'));
            
            // Update contract option styling
            this.updateContractStyling();
        }, 100);
    }
    
    safeSetText(id, value) {
        const element = document.getElementById(id);
        if (element) {
            element.textContent = value || '';
        }
    }
    
    safeSetValue(id, value) {
        const element = document.getElementById(id);
        if (element) {
            element.value = value || '';
        }
    }
    
    safeSetChecked(id, checked) {
        const element = document.getElementById(id);
        if (element) {
            element.checked = checked;
        }
    }
    
    updateContractStyling() {
        ['currentMonth', 'nextMonth', 'twoMonthsAhead'].forEach(contractId => {
            const checkbox = document.getElementById(contractId);
            if (checkbox) {
                const contractOption = checkbox.closest('.contract-option');
                if (contractOption) {
                    if (checkbox.checked) {
                        contractOption.classList.add('selected');
                    } else {
                        contractOption.classList.remove('selected');
                    }
                }
            }
        });
    }
    
    maskSensitive(value) {
        if (!value || value.length < 8) return '***';
        return value.substring(0, 4) + '***' + value.substring(value.length - 4);
    }
    
    async refreshStatus() {
        try {
            const status = await this.makeRequest('/status');
            if (status.success) {
                this.updateStatusDisplay(status.data);
            }
        } catch (error) {
            console.error('Failed to refresh status:', error);
        }
    }
    
    updateStatusDisplay(status) {
        // Service Status
        this.safeSetText('serviceStatusText', status.service_running ? 'Running' : 'Stopped');
        
        const serviceIndicator = document.getElementById('serviceIndicator');
        if (serviceIndicator) {
            serviceIndicator.className = status.service_running ? 
                'status-indicator status-online' : 'status-indicator status-offline';
        }
        
        // Update metrics
        this.safeSetText('uptime', status.uptime || '--');
        this.safeSetText('memoryUsage', status.memory_usage || '--');
        this.safeSetText('signalsToday', status.signals_today !== undefined ? status.signals_today : '--');
    }
    
    async saveConfiguration() {
        try {
            // Collect selected contracts
            const selectedContracts = [];
            if (document.getElementById('currentMonth')?.checked) selectedContracts.push('current');
            if (document.getElementById('nextMonth')?.checked) selectedContracts.push('next');
            if (document.getElementById('twoMonthsAhead')?.checked) selectedContracts.push('twoMonths');
            
            const config = {
                api_key: document.getElementById('apiKey')?.value || '',
                api_secret: document.getElementById('apiSecret')?.value || '',
                access_token: document.getElementById('accessToken')?.value || '',
                lot_size: parseInt(document.getElementById('lotSize')?.value || 35),
                num_lots: parseInt(document.getElementById('numLots')?.value || 2),
                selected_contracts: selectedContracts,
                target_points: parseFloat(document.getElementById('targetPoints')?.value || 10),
                stoploss_points: parseFloat(document.getElementById('stoplossPoints')?.value || 10)
            };
            
            if (!config.api_key || !config.access_token) {
                this.showAlert('Please enter both API Key and Access Token', 'error');
                return;
            }
            
            const result = await this.makeRequest('/config', 'POST', config);
            
            if (result.success) {
                this.showAlert('✅ Configuration saved successfully!', 'success');
                this.loadCurrentConfig();
            } else {
                this.showAlert(`❌ Save failed: ${result.error}`, 'error');
            }
        } catch (error) {
            this.showAlert(`❌ Save error: ${error.message}`, 'error');
        }
    }
    
    async validateConnection() {
        const validateButton = document.querySelector('button[onclick="validateConnection()"]');
        const validateText = document.getElementById('validateText');
        const validateLoader = document.getElementById('validateLoader');
        
        if (validateButton) validateButton.disabled = true;
        if (validateText) validateText.textContent = 'Validating...';
        if (validateLoader) validateLoader.classList.remove('hidden');
        
        try {
            const result = await this.makeRequest('/validate');
            
            if (result.success) {
                this.showAlert('✅ Connection validated successfully!', 'success');
            } else {
                this.showAlert(`❌ Validation failed: ${result.error}`, 'error');
            }
        } catch (error) {
            this.showAlert(`❌ Validation error: ${error.message}`, 'error');
        } finally {
            if (validateButton) validateButton.disabled = false;
            if (validateText) validateText.textContent = 'Validate Connection';
            if (validateLoader) validateLoader.classList.add('hidden');
        }
    }
    
    showAlert(message, type) {
        const alertContainer = document.getElementById('alertContainer');
        if (!alertContainer) return;
        
        const alertClass = type === 'success' ? 'alert-success' : 'alert-danger';
        const alertDiv = document.createElement('div');
        alertDiv.className = `alert ${alertClass}`;
        alertDiv.innerHTML = message;
        
        alertContainer.innerHTML = '';
        alertContainer.appendChild(alertDiv);
        
        // Auto-remove after 5 seconds
        setTimeout(() => {
            if (alertDiv.parentNode) {
                alertDiv.parentNode.removeChild(alertDiv);
            }
        }, 5000);
    }
    
    stopLogStream() {
        // Placeholder for log stream functionality
    }
}

// Token generation functions
function generateRequestToken() {
    const apiKey = document.getElementById('apiKey')?.value;
    if (!apiKey) {
        alert('Please enter API Key first');
        return;
    }
    
    const requestTokenUrl = `https://kite.zerodha.com/connect/login?api_key=${apiKey}&v=3`;
    window.open(requestTokenUrl, '_blank');
    
    configManager.showAlert(`
        <strong>Instructions:</strong>
        <ol>
            <li>Complete the login process in the opened window</li>
            <li>Copy the request_token from the redirected URL</li>
            <li>Use it to generate the access token</li>
        </ol>
    `, 'info');
}

function generateAccessToken() {
    const apiKey = document.getElementById('apiKey')?.value;
    const apiSecret = document.getElementById('apiSecret')?.value;
    
    if (!apiKey || !apiSecret) {
        alert('Please enter both API Key and API Secret first');
        return;
    }
    
    const requestToken = prompt('Enter the request_token from the redirect URL:');
    if (!requestToken) return;
    
    // Make request to generate access token
    const data = {
        api_key: apiKey,
        api_secret: apiSecret,
        request_token: requestToken
    };
    
    configManager.makeRequest('/generate_access_token', 'POST', data)
        .then(result => {
            if (result.success) {
                document.getElementById('accessToken').value = result.access_token;
                configManager.showAlert('✅ Access token generated and filled automatically!', 'success');
            } else {
                alert('Failed to generate access token: ' + result.error);
            }
        })
        .catch(error => {
            alert('Error generating access token: ' + error.message);
        });
}

// Global functions
function validateConnection() {
    configManager.validateConnection();
}

function saveConfiguration() {
    configManager.saveConfiguration();
}

function toggleContract(contractId) {
    const checkbox = document.getElementById(contractId);
    if (checkbox) {
        checkbox.checked = !checkbox.checked;
        
        const contractOption = checkbox.closest('.contract-option');
        if (contractOption) {
            if (checkbox.checked) {
                contractOption.classList.add('selected');
            } else {
                contractOption.classList.remove('selected');
            }
        }
    }
}

// Initialize when DOM is ready
let configManager;
document.addEventListener('DOMContentLoaded', function() {
    configManager = new ConfigManager();
});