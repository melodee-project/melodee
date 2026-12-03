# Shared proxy headers for every same-origin route. Buffering stays enabled here;
# streaming/SSE routes include melodee-streaming.inc as well.
proxy_http_version 1.1;
proxy_set_header Host $http_host;
proxy_set_header X-Real-IP $remote_addr;
# This is the sole trusted edge, never trust incoming forwarded-for values.
proxy_set_header X-Forwarded-For $remote_addr;
proxy_set_header X-Forwarded-Proto https;
proxy_set_header X-Forwarded-Host $http_host;
# The externally published port comes from this trusted deployment's listen
# configuration: 443 in production and the configured development edge port
# (8443) in development. A client-supplied X-Forwarded-Port is always replaced.
proxy_set_header X-Forwarded-Port $server_port;
proxy_set_header Origin $http_origin;
proxy_set_header Sec-Fetch-Mode $http_sec_fetch_mode;
proxy_set_header Sec-Fetch-Site $http_sec_fetch_site;
proxy_set_header Sec-Fetch-Dest $http_sec_fetch_dest;
proxy_set_header Connection "";
# Correlation id: overwrite any client-supplied value so the edge log and the
# response header always describe the same request.
proxy_set_header X-Request-Id $request_id;
add_header X-Request-Id $request_id always;
# nginx add_header inheritance is all-or-nothing: a location that declares any
# add_header (as this include does) inherits none from the server block. HSTS is
# therefore repeated here so every proxied production route keeps it.
add_header Strict-Transport-Security "max-age=31536000" always;
proxy_redirect off;
proxy_connect_timeout 5s;
# Read timeout stays at the nginx default here; streaming.inc overrides it.
