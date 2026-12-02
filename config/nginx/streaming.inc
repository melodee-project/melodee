# Streaming and SSE routes only: never buffer responses, allow long-lived reads.
# Keep this separate from proxy.inc so static UI/API responses stay buffered.
proxy_buffering off;
proxy_read_timeout 3600s;
