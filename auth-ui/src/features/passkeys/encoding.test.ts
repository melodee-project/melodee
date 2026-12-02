import { describe, expect, it } from "vitest";
import {
  b64urlToBytes,
  bytesToB64url,
  serializeAssertionCredential,
  serializeRegistrationCredential,
  toCreationOptions,
  toRequestOptions,
} from "./encoding";

function bytes(value: number[]): ArrayBuffer {
  return new Uint8Array(value).buffer;
}

describe("WebAuthn encoding", () => {
  it("round-trips base64url without padding", () => {
    expect(bytesToB64url(bytes([0, 1, 2, 253, 254, 255]))).toBe("AAEC_f7_");
    expect(Array.from(new Uint8Array(b64urlToBytes("AAEC_f7_")))).toEqual([
      0, 1, 2, 253, 254, 255,
    ]);
  });

  it("decodes server creation options into browser buffers", () => {
    const options = toCreationOptions({
      challenge: "AQID",
      rp: { id: "localhost", name: "Melodee" },
      user: { id: "AQID", name: "account-id", displayName: "Melodee Account" },
      pubKeyCredParams: [{ type: "public-key", alg: -7 }],
      excludeCredentials: [
        { type: "public-key", id: "BAUG", transports: ["internal", "hybrid"] },
      ],
      timeout: 60_000,
      authenticatorSelection: {
        authenticatorAttachment: "platform",
        residentKey: "preferred",
        userVerification: "required",
      },
      attestation: "none",
    });
    expect(new Uint8Array(options.challenge as ArrayBuffer)).toEqual(
      new Uint8Array([1, 2, 3]),
    );
    expect(new Uint8Array(options.user.id as ArrayBuffer)).toEqual(
      new Uint8Array([1, 2, 3]),
    );
    expect(options.excludeCredentials?.[0]?.id).toBeInstanceOf(ArrayBuffer);
    expect(options.authenticatorSelection?.userVerification).toBe("required");
  });

  it("decodes server request options into browser buffers", () => {
    const options = toRequestOptions({
      challenge: "AQID",
      rpId: "localhost",
      timeout: 60_000,
      allowCredentials: [],
      userVerification: "required",
    });
    expect(new Uint8Array(options.challenge as ArrayBuffer)).toEqual(
      new Uint8Array([1, 2, 3]),
    );
    expect(options.rpId).toBe("localhost");
    expect(options.allowCredentials).toBeUndefined();
  });

  it("serializes registration and assertion responses", () => {
    const registration = serializeRegistrationCredential({
      type: "public-key",
      id: "AQID",
      response: {
        attestationObject: bytes([10, 11]),
        clientDataJSON: bytes([12, 13]),
        getTransports: () => ["internal"],
      },
    } as unknown as Credential);
    expect(registration).toEqual({
      id: "AQID",
      transports: ["internal"],
      attestationObject: "Cgs",
      clientDataJSON: "DA0",
    });

    const assertion = serializeAssertionCredential({
      type: "public-key",
      id: "AQID",
      response: {
        authenticatorData: bytes([20]),
        signature: bytes([21, 22]),
        clientDataJSON: bytes([23]),
        userHandle: bytes([24]),
      },
    } as unknown as Credential);
    expect(assertion).toEqual({
      id: "AQID",
      authenticatorData: "FA",
      signature: "FRY",
      clientDataJSON: "Fw",
      userHandle: "GA",
    });
  });

  it("returns null when the user cancels or no credential is returned", () => {
    expect(serializeRegistrationCredential(null)).toBeNull();
    expect(serializeAssertionCredential(null)).toBeNull();
  });
});
