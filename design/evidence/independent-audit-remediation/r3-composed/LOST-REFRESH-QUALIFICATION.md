# Genuine lost refresh-response browser qualification

Composed stack `corrective-r11-120054`; Chromium; Admin UI and Auth UI in one
context; actual edge/API.

The harness deliberately separates the browser from the committed refresh:

1. Both applications are forced to a 401 and issue a refresh.
2. Browser refresh requests are **aborted before reaching the API**; the browser
   never receives a response or Set-Cookie.
3. A separate Node HTTPS request sends the captured old cookie + CSRF to the real
   API. The server commits rotation and returns 200; the response is discarded,
   outside the browser cookie jar.
4. The browser remains on the consumed old cookie. After more than the 5 s
   fallback lease, the route is removed and both applications reload.
5. The browser's retry uses the consumed cookie, is rejected as replay, the
   family is revoked, and both applications require reauthentication.

Both Web Locks enabled and disabled passed **8/8** checks:

- browser refresh got no replacement credential;
- upstream commit returned 200;
- no browser refresh received 200;
- replay was rejected (401) and old cookie lost access;
- both apps ended unauthenticated;
- retries remained bounded (one aborted browser refresh per app).

Artifacts: `lost-refresh-locks.json`, `lost-refresh-no-locks.json`.
