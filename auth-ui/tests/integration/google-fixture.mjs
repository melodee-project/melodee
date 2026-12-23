#!/usr/bin/env node
// Controlled OpenID Connect / Google Identity Services fixture.
//
// This is disposable test infrastructure, not a Google product and not part of
// the Auth UI. It lets the real API run its authorization-code + PKCE and ID-token
// verification paths without live Google credentials. The browser reaches the
// authorization page over the disposable HTTPS certificate; the API reaches the
// token and JWKS endpoints over loopback HTTP.
import { createHash, generateKeyPairSync, sign, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import http from "node:http";
import https from "node:https";

const HTTP_PORT = Number(process.env.GOOGLE_FIXTURE_HTTP_PORT ?? 18084);
const HTTPS_PORT = Number(process.env.GOOGLE_FIXTURE_HTTPS_PORT ?? 19443);
const CLIENT_ID = process.env.GOOGLE_FIXTURE_CLIENT_ID ?? "fixture-client";
const CLIENT_SECRET = process.env.GOOGLE_FIXTURE_CLIENT_SECRET ?? "fixture-secret";
const ISSUER = process.env.GOOGLE_FIXTURE_ISSUER ?? "https://google-fixture.test";
const CERT = process.env.GOOGLE_FIXTURE_TLS_CERT;
const KEY = process.env.GOOGLE_FIXTURE_TLS_KEY;
const KID = "fixture-key-1";
const CODE_TTL_MS = 10 * 60 * 1_000;

const { publicKey, privateKey } = generateKeyPairSync("rsa", {
  modulusLength: 2048,
});
const publicJwk = {
  ...publicKey.export({ format: "jwk" }),
  kid: KID,
  alg: "RS256",
  use: "sig",
};

const codes = new Map();
const pendingRequests = new Map();

function b64url(value) {
  return Buffer.from(value).toString("base64url");
}

function idToken({ nonce, sub }) {
  const now = Math.floor(Date.now() / 1000);
  const header = b64url(JSON.stringify({ alg: "RS256", typ: "JWT", kid: KID }));
  const payload = b64url(
    JSON.stringify({
      iss: ISSUER,
      aud: CLIENT_ID,
      sub,
      iat: now,
      exp: now + 600,
      nonce,
      email: `${sub}@example.test`,
      email_verified: true,
    }),
  );
  const signingInput = `${header}.${payload}`;
  const signature = sign("RSA-SHA256", Buffer.from(signingInput), privateKey);
  return `${signingInput}.${b64url(signature)}`;
}

function redirect(res, location) {
  res.writeHead(303, {
    Location: location,
    "Cache-Control": "no-store",
    "Referrer-Policy": "no-referrer",
  });
  res.end();
}

function json(res, status, body) {
  const payload = JSON.stringify(body);
  res.writeHead(status, {
    "Content-Type": "application/json",
    "Cache-Control": "no-store",
    "Content-Length": Buffer.byteLength(payload),
  });
  res.end(payload);
}

function parseBody(req) {
  return new Promise((resolve, reject) => {
    let data = "";
    req.on("data", (chunk) => {
      data += chunk;
      if (data.length > 64 * 1024) {
        reject(new Error("body too large"));
        req.destroy();
      }
    });
    req.on("end", () => resolve(new URLSearchParams(data)));
    req.on("error", reject);
  });
}

function pruneCodes() {
  const now = Date.now();
  for (const [code, record] of codes) {
    if (record.expiresAt <= now) codes.delete(code);
  }
}

function authorizePage(params) {
  const required = [
    "client_id",
    "redirect_uri",
    "response_type",
    "state",
    "nonce",
    "code_challenge",
  ];
  for (const name of required) {
    if (!params.get(name)) {
      return { error: `missing ${name}` };
    }
  }
  if (params.get("client_id") !== CLIENT_ID) {
    return { error: "unknown client_id" };
  }
  if (params.get("response_type") !== "code") {
    return { error: "unsupported response_type" };
  }
  if (params.get("code_challenge_method") !== "S256") {
    return { error: "PKCE S256 is required" };
  }
  return { params };
}

function authorizedHtml(requestId) {
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Controlled Google fixture</title>
<style>body{font-family:system-ui,sans-serif;max-width:34rem;margin:3rem auto;padding:0 1rem}label{display:block;margin:.5rem 0}button{margin:.5rem .5rem .5rem 0;padding:.5rem .9rem}.note{color:#555;font-size:.9rem}</style>
</head><body>
<h1>Controlled Google fixture</h1>
<p class="note">Disposable test identity provider. This page is not Google and is never served in production.</p>
<form method="post" action="/complete">
<input type="hidden" name="request_id" value="${requestId}">
<label>Sign in as
<select name="sub">
<option value="fixture-listener">Fixture Listener</option>
<option value="fixture-other">Fixture Other Account</option>
</select>
</label>
<button type="submit" name="decision" value="allow">Continue</button>
<button type="submit" name="decision" value="deny">Cancel</button>
</form>
</body></html>`;
}

async function handle(req, res) {
  const url = new URL(req.url, `http://${req.headers.host ?? "localhost"}`);
  if (req.method === "GET" && url.pathname === "/health") {
    return json(res, 200, { status: "ok" });
  }
  if (req.method === "GET" && url.pathname === "/jwks") {
    return json(res, 200, { keys: [publicJwk] });
  }
  if (req.method === "GET" && url.pathname === "/authorize") {
    const parsed = authorizePage(url.searchParams);
    if (parsed.error) return json(res, 400, { error: parsed.error });
    const requestId = randomBytes(16).toString("hex");
    pendingRequests.set(requestId, {
      clientId: parsed.params.get("client_id") ?? "",
      redirectUri: parsed.params.get("redirect_uri") ?? "",
      state: parsed.params.get("state") ?? "",
      nonce: parsed.params.get("nonce") ?? "",
      codeChallenge: parsed.params.get("code_challenge") ?? "",
    });
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      "Referrer-Policy": "no-referrer",
      "X-Frame-Options": "DENY",
      "Content-Security-Policy":
        "default-src 'none'; style-src 'unsafe-inline'; form-action *; frame-ancestors 'none'",
    });
    return res.end(authorizedHtml(requestId));
  }
  if (req.method === "POST" && url.pathname === "/complete") {
    const body = await parseBody(req);
    const pending = pendingRequests.get(body.get("request_id") ?? "");
    if (pending) pendingRequests.delete(body.get("request_id") ?? "");
    const redirectUri = pending?.redirectUri ?? body.get("redirect_uri") ?? "";
    const state = pending?.state ?? body.get("state") ?? "";
    const clientId = pending?.clientId ?? body.get("client_id") ?? "";
    const nonce = pending?.nonce ?? body.get("nonce") ?? "";
    const codeChallenge = pending?.codeChallenge ?? body.get("code_challenge") ?? "";
    let parsedRedirect;
    try {
      parsedRedirect = new URL(redirectUri);
    } catch {
      return json(res, 400, { error: "invalid redirect_uri" });
    }
    const allowedProtocol =
      parsedRedirect.protocol === "https:" || parsedRedirect.protocol === "http:";
    const allowedHost =
      parsedRedirect.hostname === "127.0.0.1" ||
      parsedRedirect.hostname === "localhost" ||
      parsedRedirect.hostname.endsWith(".test");
    if (!allowedProtocol || !allowedHost) {
      return json(res, 400, { error: "invalid redirect_uri" });
    }
    if (body.get("decision") !== "allow") {
      parsedRedirect.searchParams.set("error", "access_denied");
      parsedRedirect.searchParams.set("state", state);
      return redirect(res, parsedRedirect.toString());
    }
    const code = randomBytes(24).toString("hex");
    codes.set(code, {
      clientId,
      redirectUri: parsedRedirect.toString(),
      nonce,
      codeChallenge,
      sub: body.get("sub") === "fixture-other" ? "fixture-other" : "fixture-listener",
      expiresAt: Date.now() + CODE_TTL_MS,
    });
    parsedRedirect.searchParams.set("code", code);
    parsedRedirect.searchParams.set("state", state);
    return redirect(res, parsedRedirect.toString());
  }
  if (req.method === "POST" && url.pathname === "/token") {
    const body = await parseBody(req);
    pruneCodes();
    const record = codes.get(body.get("code") ?? "");
    if (!record) return json(res, 400, { error: "invalid_grant" });
    codes.delete(body.get("code"));
    if (
      body.get("client_id") !== record.clientId ||
      body.get("client_secret") !== CLIENT_SECRET ||
      body.get("redirect_uri") !== record.redirectUri ||
      body.get("grant_type") !== "authorization_code"
    ) {
      return json(res, 400, { error: "invalid_client" });
    }
    const verifier = body.get("code_verifier") ?? "";
    const challenge = createHash("sha256").update(verifier).digest("base64url");
    if (challenge !== record.codeChallenge) {
      return json(res, 400, { error: "invalid_grant", detail: "PKCE mismatch" });
    }
    return json(res, 200, {
      id_token: idToken(record),
      token_type: "Bearer",
      expires_in: 600,
    });
  }
  if (req.method === "GET" && url.pathname === "/gsi/mint") {
    const nonce = url.searchParams.get("nonce");
    if (!nonce) return json(res, 400, { error: "nonce is required" });
    const sub =
      url.searchParams.get("sub") === "fixture-other"
        ? "fixture-other"
        : "fixture-listener";
    return json(res, 200, { credential: idToken({ nonce, sub }) });
  }
  return json(res, 404, { error: "not found" });
}

const httpServer = http.createServer((req, res) => {
  handle(req, res).catch((error) => {
    json(res, 500, { error: String(error) });
  });
});
httpServer.listen(HTTP_PORT, "127.0.0.1", () => {
  process.stdout.write(`google-fixture: http on 127.0.0.1:${HTTP_PORT}\n`);
});

if (CERT && KEY) {
  const httpsServer = https.createServer(
    { cert: readFileSync(CERT), key: readFileSync(KEY) },
    (req, res) => {
      handle(req, res).catch((error) => {
        json(res, 500, { error: String(error) });
      });
    },
  );
  httpsServer.listen(HTTPS_PORT, "127.0.0.1", () => {
    process.stdout.write(`google-fixture: https on 127.0.0.1:${HTTPS_PORT}\n`);
  });
}

for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => {
    httpServer.close();
    process.exit(0);
  });
}
