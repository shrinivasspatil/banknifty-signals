function newGenerateRequestToken() {
    const apiKey = document.getElementById("apiKey").value;
    if (!apiKey) {
        alert("Please enter API Key first");
        return;
    }
    const url = "https://kite.zerodha.com/connect/login?api_key=" + apiKey + "&v=3";
    window.open(url, "_blank");
}

async function newGenerateAccessToken() {
    const requestToken = document.getElementById("requestTokenInput").value;
    if (!requestToken) {
        alert("Please enter request token first");
        return;
    }
    try {
        const response = await fetch("/api/generate-token", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ request_token: requestToken })
        });
        const result = await response.json();
        if (result.success) {
            document.getElementById("generatedAccessToken").value = result.access_token;
            alert("Success! Access token generated.");
        } else {
            alert("Error: " + result.error);
        }
    } catch (error) {
        alert("Error: " + error.message);
    }
}

function copyToClipboard(elementId) {
    const element = document.getElementById(elementId);
    element.select();
    navigator.clipboard.writeText(element.value);
    alert("Copied to clipboard!");
}

async function loadConfiguration() {
    try {
        const response = await fetch("/api/config");
        const result = await response.json();
        
        if (result.success && result.data) {
            const config = result.data;
            
            const apiKeyField = document.getElementById("apiKey");
            const apiSecretField = document.getElementById("apiSecret");
            const accessTokenField = document.getElementById("accessToken");
            
            if (apiKeyField) apiKeyField.value = config.api_key || "";
            if (apiSecretField) apiSecretField.value = config.api_secret || "";
            if (accessTokenField) accessTokenField.value = config.access_token || "";
        }
    } catch (error) {
        console.error("Failed to load configuration:", error);
    }
}

window.onload = function() {
    loadConfiguration();
};
