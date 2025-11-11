import json
import re
import os
import subprocess
import psutil
from datetime import datetime
from flask import Flask, request, jsonify, send_from_directory


def update_main_rs(api_key, api_secret, access_token):
    """Update main.rs with new credentials"""
    main_rs_path = '/home/ubuntu/banknifty-signals/src/main.rs'
    
    try:
        with open(main_rs_path, 'r') as f:
            content = f.read()
        
        # Update constants
        content = re.sub(
            r'const API_KEY: &str = "[^"]*"',
            f'const API_KEY: &str = "{api_key}"',
            content
        )
        content = re.sub(
            r'const API_SECRET: &str = "[^"]*"',
            f'const API_SECRET: &str = "{api_secret}"',
            content
        )
        content = re.sub(
            r'const ACCESS_TOKEN: &str = "[^"]*"',
            f'const ACCESS_TOKEN: &str = "{access_token}"',
            content
        )
        
        with open(main_rs_path, 'w') as f:
            f.write(content)
        
        return True
    except Exception as e:
        print(f"Error updating main.rs: {e}")
        return False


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
        config['last_updated'] = datetime.now().strftime('%Y-%m-%dT%H:%M:%S')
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
        
        # Save to config file
        config_success = save_config(data)
        
        # Update main.rs if we have credentials
        api_key = data.get('api_key', '')
        api_secret = data.get('api_secret', '')
        access_token = data.get('access_token', '')
        
        main_rs_success = True
        if api_key and access_token:
            main_rs_success = update_main_rs(api_key, api_secret, access_token)
        
        if config_success and main_rs_success:
            return jsonify({'success': True, 'message': 'Configuration and main.rs updated successfully'})
        elif config_success:
            return jsonify({'success': True, 'message': 'Configuration saved but main.rs update failed'})
        else:
            return jsonify({'success': False, 'error': 'Failed to save configuration'})
    except Exception as e:
        return jsonify({'success': False, 'error': str(e)})

@app.route('/api/status', methods=['GET'])
def get_status():
    try:
        # Check if signal generator is running
        result = subprocess.run(['pgrep', '-f', 'signal_generator'], capture_output=True, text=True)
        service_running = len(result.stdout.strip()) > 0
        
        # Get system uptime using psutil
        boot_time = psutil.boot_time()
        uptime_seconds = datetime.now().timestamp() - boot_time
        hours = int(uptime_seconds // 3600)
        minutes = int((uptime_seconds % 3600) // 60)
        uptime_str = f'{hours}h {minutes}m'
        
        # Get memory usage of signal generator process
        memory_usage = 'N/A'
        if service_running:
            try:
                pids = result.stdout.strip().split('\n')
                if pids and pids[0]:
                    proc = psutil.Process(int(pids[0]))
                    memory_mb = proc.memory_info().rss / 1024 / 1024
                    memory_usage = f'{memory_mb:.1f} MB'
            except:
                memory_usage = 'N/A'
        
        # Count signals today from log files
        signals_today = 0
        try:
            log_files = ['/home/ubuntu/signal_generator.log', '/home/ubuntu/service.log']
            today_str = datetime.now().strftime('%Y-%m-%d')
            
            for log_file in log_files:
                if os.path.exists(log_file):
                    with open(log_file, 'r') as f:
                        content = f.read()
                        # Count occurrences of signal generation messages for today
                        signals_today += content.count(f'{today_str}') // 10  # Rough estimate
        except:
            signals_today = 0
        
        return jsonify({
            'success': True,
            'data': {
                'service_running': service_running,
                'uptime': uptime_str,
                'memory_usage': memory_usage,
                'signals_today': signals_today
            }
        })
    except Exception as e:
        print(f'Status error: {e}')
        return jsonify({
            'success': True,
            'data': {
                'service_running': False,
                'uptime': 'Error',
                'memory_usage': 'Error',
                'signals_today': 0
            }
        })

@app.route('/api/validate', methods=['POST'])
def validate_connection():
    try:
        # Get current config
        config = load_config()
        
        api_key = config.get('api_key', '')
        access_token = config.get('access_token', '')
        
        if not api_key or not access_token:
            return jsonify({'success': False, 'error': 'API Key and Access Token are required'})
        
        # Try to import kiteconnect and validate
        try:
            import requests
            
            # Test Kite API connection
            headers = {
                'X-Kite-Version': '3',
                'Authorization': f'token {api_key}:{access_token}'
            }
            
            response = requests.get('https://api.kite.trade/user/profile', headers=headers, timeout=10)
            
            if response.status_code == 200:
                profile = response.json()
                return jsonify({
                    'success': True, 
                    'message': f'Connection successful! User: {profile.get("data", {}).get("user_name", "Unknown")}'
                })
            else:
                return jsonify({
                    'success': False, 
                    'error': f'API returned status {response.status_code}: {response.text}'
                })
        except ImportError:
            return jsonify({'success': False, 'error': 'requests library not available'})
        except Exception as e:
            return jsonify({'success': False, 'error': f'Connection failed: {str(e)}'})
            
    except Exception as e:
        return jsonify({'success': False, 'error': f'Validation error: {str(e)}'})
    return jsonify({'success': True, 'message': 'Connection validated successfully'})

@app.route('/api/generate-token', methods=['POST'])
def generate_access_token():
    try:
        data = request.json
        api_key = data.get('api_key')
        api_secret = data.get('api_secret')
        request_token = data.get('request_token')
        
        if not all([api_key, api_secret, request_token]):
            return jsonify({'success': False, 'error': 'API Key, Secret and Request Token are required'})
        
        # Generate access token using Kite API
        import requests
        import hashlib
        
        # Generate checksum
        checksum = hashlib.sha256((api_key + request_token + api_secret).encode()).hexdigest()
        
        token_data = {
            'api_key': api_key,
            'request_token': request_token,
            'checksum': checksum
        }
        
        response = requests.post('https://api.kite.trade/session/token', data=token_data, timeout=10)
        
        if response.status_code == 200:
            result = response.json()
            if result.get('status') == 'success':
                access_token = result['data']['access_token']
                
                # Update main.rs with new token
                main_rs_updated = update_main_rs(api_key, api_secret, access_token)
                
                # Also save to config
                config = load_config()
                config.update({
                    'api_key': api_key,
                    'api_secret': api_secret,
                    'access_token': access_token
                })
                save_config(config)
                
                return jsonify({
                    'success': True, 
                    'access_token': access_token,
                    'main_rs_updated': main_rs_updated
                })
            else:
                return jsonify({'success': False, 'error': result.get('message', 'Unknown error')})
        else:
            return jsonify({'success': False, 'error': f'API returned status {response.status_code}'})
            
    except Exception as e:
        return jsonify({'success': False, 'error': f'Token generation failed: {str(e)}'})
@app.route('/api/rebuild', methods=['POST'])
def rebuild_service():
    try:
        # Stop the current service
        subprocess.run(['pkill', '-f', 'signal_generator'], capture_output=True)
        
        # Change to project directory and rebuild
        os.chdir('/home/ubuntu/banknifty-signals')
        
        # Build the project
        build_result = subprocess.run(['/home/ubuntu/.cargo/bin/cargo', 'build', '--release'], 
                                    capture_output=True, text=True, timeout=120)
        
        if build_result.returncode != 0:
            return jsonify({
                'success': False, 
                'error': f'Build failed: {build_result.stderr}'
            })
        
        # Start the service again
        subprocess.Popen(['nohup', './target/release/signal_generator', 'monitor'], 
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        
        return jsonify({
            'success': True, 
            'message': 'Service rebuilt and restarted successfully'
        })
        
    except Exception as e:
        return jsonify({
            'success': False, 
            'error': f'Rebuild failed: {str(e)}'
        })

if __name__ == '__main__':
    print('🚀 Starting BANKNIFTY Configuration Server...')
    print(f'📁 Base Directory: {BASE_DIR}')
    print(f'📄 Config File: {CONFIG_FILE}')
    print('🌐 Web Interface: http://localhost:8081')
    print('=' * 50)
    
    app.run(host='0.0.0.0', port=8081, debug=True)
