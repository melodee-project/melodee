#!/usr/bin/env node
// Deterministic device-authorization grant client used by the disposable
// integration suite. It is a real native client of the published API (no
// browser headers, no cookies) and is deliberately not a stand-in for the
// melodee-cli product; the CLI's own contract pin is tracked separately.
//
// The access credential is printed once to stdout for the test process and is
// never written to disk, a report, a log or the browser.
import { setTimeout as delay } from "node:timers/promises";

const BASE = (process.env.MELODEE_API_BASE_URL ?? "http://127.0.0.1:8080").replace(
  /\/$/,
  "",
);
const CLIENT_ID = process.env.MELODEE_DEVICE_CLIENT_ID ?? "melodee-cli";
const args = process.argv.slice(2);

function fail(message, code = 6) {
  process.stderr.write(`${message}\n`);
  process.exit(code);
}

function option(name, fallback = undefined) {
  const index = args.indexOf(name);
  if (index === -1) return fallback;
  return args[index + 1];
}

function options(name) {
  const values = [];
  for (let index = 0; index < args.length; index += 1) {
    if (args[index] === name && args[index + 1]) values.push(args[index + 1]);
  }
  return values;
}

async function request(path, init = {}) {
  const response = await fetch(`${BASE}${path}`, {
    ...init,
    headers: {
      Accept: "application/json",
      ...(init.body ? { "Content-Type": "application/json" } : {}),
      ...(init.headers ?? {}),
    },
  });
  const text = await response.text();
  let body = null;
  if (text) {
    try {
      body = JSON.parse(text);
    } catch {
      body = text;
    }
  }
  return { status: response.status, body };
}

async function login() {
  const scopes = options("--scope");
  const requested = scopes.length > 0 ? scopes : ["catalog.read"];
  const started = await request("/api/v1/auth/device/code", {
    method: "POST",
    body: JSON.stringify({ clientId: CLIENT_ID, scopes: requested }),
  });
  if (started.status !== 200) {
    fail(
      `DEVICE_START_FAILED ${started.status} ${started.body?.error?.code ?? "unknown"}`,
      6,
    );
  }
  const grant = started.body;
  process.stdout.write(
    `MELODEE_DEVICE_GRANT ${JSON.stringify({
      userCode: grant.userCode,
      verificationUri: grant.verificationUri,
      expiresIn: grant.expiresIn,
    })}\n`,
  );
  let intervalMs = Math.max(1, Number(grant.interval ?? 5)) * 1_000;
  const deadline = Date.now() + Number(grant.expiresIn ?? 600) * 1_000;
  while (Date.now() < deadline) {
    await delay(intervalMs);
    const polled = await request("/api/v1/auth/device/token", {
      method: "POST",
      body: JSON.stringify({
        clientId: CLIENT_ID,
        deviceCode: grant.deviceCode,
      }),
    });
    if (polled.status === 200 && polled.body?.accessToken) {
      process.stdout.write(
        `MELODEE_DEVICE_CREDENTIAL ${JSON.stringify({
          accessToken: polled.body.accessToken,
          tokenType: polled.body.tokenType,
          scopes: polled.body.scopes,
          expiresIn: polled.body.expiresIn,
        })}\n`,
      );
      return;
    }
    const code = polled.body?.error?.code;
    if (code === "authorization_pending") continue;
    if (code === "slow_down") {
      intervalMs += 5_000;
      continue;
    }
    if (code === "access_denied") fail("AUTH_DENIED");
    if (code === "expired_token") fail("AUTH_EXPIRED");
    fail(`DEVICE_TOKEN_FAILED ${polled.status} ${code ?? "unknown"}`);
  }
  fail("AUTH_EXPIRED");
}

async function revoke() {
  const token = option("--token");
  if (!token) fail("--token is required");
  const response = await request("/api/v1/auth/automation-tokens/self", {
    method: "DELETE",
    headers: { Authorization: `Bearer ${token}` },
  });
  if (response.status !== 204) {
    fail(`REVOKE_FAILED ${response.status}`);
  }
  process.stdout.write("REVOKED\n");
}

const command = args[0];
if (command === "login") {
  await login();
} else if (command === "revoke") {
  await revoke();
} else {
  fail("usage: device-client.mjs login [--scope <scope>] | revoke --token <token>", 2);
}
