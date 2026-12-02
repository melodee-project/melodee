# Shared proxy headers for every same-origin route. Buffering stays enabled here;
# streaming/SSE routes include melodee-streaming.inc as well.
proxy_http_version 1.1;
proxy_set_header Host $http_host;
proxy_set_header X-Real-IP $remote_addr;
# This is the sole trusted edge, never trust incoming forwarded-for values.
proxy_set_header X-Forwarded-For $remote_addr;
proxy_set_header X-Forwarded-Proto https;
proxy_set_header X-Forwarded-Host $http_host;
proxy_set_header X-Forwarded-Port 443;
proxy_set_header Origin $http_origin;
proxy_set_header Sec-Fetch-Mode $http_sec_fetch_mode;
proxy_set_header Sec-Fetch-Site $http_sec_fetch_site;
proxy_set_header Sec-Fetch-Dest $http_sec_fetch_dest;
proxy_set_header Connection "";
proxy_redirect off;
proxy_connect_timeout 5s;
# Read timeout stays at the nginx default here; streaming.inc overrides it.
