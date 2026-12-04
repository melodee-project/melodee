/**
 * Render a fetched image as a `data:` URI. The Admin UI ships a CSP
 * `img-src 'self' data:` policy, so `blob:` object URLs are refused by the
 * browser for <img> sources. Published artwork derivatives are small (tens of
 * kilobytes), so inline sources are cheap and stay inside the existing policy.
 */
export function toInlineImage(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? new Error("unreadable blob"));
    reader.onload = () => resolve(String(reader.result));
    reader.readAsDataURL(blob);
  });
}
