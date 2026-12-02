/** Trigger a client-side download of an API response. The bytes are exactly the
 * returned document; no historical data or client aggregation is added. */
export function downloadBlob(filename: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.rel = "noopener";
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 0);
}

export function downloadJson(filename: string, value: unknown): void {
  downloadBlob(
    filename,
    new Blob([`${JSON.stringify(value, null, 2)}\n`], { type: "application/json" }),
  );
}

export function downloadCsv(filename: string, value: string): void {
  downloadBlob(filename, new Blob([value], { type: "text/csv;charset=utf-8" }));
}

export function downloadText(filename: string, value: string): void {
  downloadBlob(filename, new Blob([value], { type: "text/plain;charset=utf-8" }));
}
