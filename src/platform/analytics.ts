// Analytics was PostHog-based in the browser build. The desktop hub ships
// without a telemetry client, so every entry point below is a zero-op stub
// that keeps the exact same signature OpenMouse's modules import.

/** Event OpenMouse's settings UI listens for to reveal its diagnostics switch. */
export const ANALYTICS_READY_EVENT = "openmouse-analytics-ready";

/** Whether anonymous diagnostics are being sent. Never, in the desktop hub. */
export function analyticsEnabled(): boolean {
  return false;
}

export function setAnalyticsEnabled(_enabled: boolean): void {
  // No telemetry client: nothing to opt in or out of.
}

/** Whether this build reports anything, so Settings can hide a dead switch. */
export function analyticsAvailable(): boolean {
  return false;
}

/** Numeric/vendor device facts only: never serials, receiver ids or free-text names. */
export interface DeviceFacts {
  vendorId?: number;
  productId?: number;
  vendor?: string;
  brand?: string;
}

export function deviceProps(device: DeviceFacts | null | undefined): Record<string, string | number> {
  const props: Record<string, string | number> = {};
  if (!device) return props;
  if (device.vendorId !== undefined) props.vendor_id = device.vendorId;
  if (device.productId !== undefined) props.product_id = device.productId;
  if (device.vendor) props.vendor = device.vendor.slice(0, 40);
  if (device.brand) props.brand = device.brand.slice(0, 40);
  return props;
}

/** Text with emails, paths and long hex ids (serials, receiver ids) removed, and capped. */
function scrubText(raw: string): string {
  return raw
    .replace(/[\w.+-]+@[\w-]+\.[\w.]+/g, "<email>")
    .replace(/(?:[A-Za-z]:)?[\\/][\w .\\/-]{3,}/g, "<path>")
    .replace(/\b[0-9a-fA-F]{12,}\b/g, "<id>")
    .slice(0, 200);
}

export function scrubError(error: unknown): { error_name: string; error_message: string } {
  const name = error instanceof Error ? error.name : "Error";
  return { error_name: name, error_message: scrubText(error instanceof Error ? error.message : String(error)) };
}

export function track(_event: string, _props?: Record<string, unknown>): void {
  // Telemetry is not part of this build; calls stay in place so code paths keep compiling.
}
