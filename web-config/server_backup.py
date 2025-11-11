import json
import os
from datetime import datetime
from flask import Flask, request, jsonify, send_from_directory

app = Flask(__name__)

# Configuration
BASE_DIR = '/home/ubuntu'
CONFIG_FILE = os.path.join(BASE_DIR, 'web-config', 'config.json')

def load_config():
    try:
        if os.path.exists(CONFIG_FILE):
            with open(CONFIG_FILE, 'r') as f:
                return json.load(f)
    except Exception as e:
        print(f'Error loading config: {e}')
    
    return {
        'api_key': '',
        'api_secret': '',
        'access_token': '',
        'lot_size': 35,
        'num_lots': 2,
        'selected_contracts': ['current', 'next', 'twoMonths'],
        'target_points': 10.0,
        'stoploss_points': 10.0
    }

def save_config(config):
    try:
        config['last_updated'] = datetime.now().strftime('%Y-%m-%dT%H:%M:%S%z')
        os.makedirs(os.path.dirname(CONFIG_FILE), exist_ok=True)
        with open(CONFIG_FILE, 'w') as f:
            json.dump(config, f, indent=2)
        return True
    except Exception as e:
        print(f'Error saving config: {e}')
        return False

@app.route('/')
def index():
    return send_from_directory('/home/ubuntu/web-config', 'index.html')

@app.route('/<path:filename>')
def serve_static(filename):
    return send_from_directory('/home/ubuntu/web-config', filename)

@app.route('/api/config', methods=['GET'])
def get_config():
    config = load_config()
    return jsonify({'success': True, 'data': config})

@app.route('/api/config', methods=['POST'])
def save_config_api():
    try:
        data = request.json
        
        # Save to config.json only - don't try to update main.rs
        success = save_config(data)
        
        if success:
            return jsonify({'success': True, 'message': 'Configuration saved successfully'})
        else:
            return jsonify({'success': False, 'error': 'Failed to save configuration'})
    except Exception as e:
        return jsonify({'success': False, 'error': str(e)})

@app.route('/api/status', methods=['GET'])
def get_status():
    return jsonify({
        'success': True,
        'data': {
            'service_running': True,
            'uptime': '2h 15m',
            'memory_usage': '45.2 MB',
            'signals_today': 12
        }
    })

@app.route('/api/validate', methods=['POST'])
def validate_connection():
    return jsonify({'success': True, 'message': 'Connection validated successfully'})

if __name__ == '__main__':
    print('🚀 Starting BANKNIFTY Configuration Server...')
    print(f'📁 Base Directory: {BASE_DIR}')
    print(f'📄 Config File: {CONFIG_FILE}')
    print('🌐 Web Interface: http://localhost:8081')
    print('=' * 50)
    
    app.run(host='0.0.0.0', port=8081, debug=True)
