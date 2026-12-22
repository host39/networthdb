/** Whether what goes to this address could be read on the way through the internet. */
export function isExposed(address: string): boolean {
  const url = URL.parse(address.trim());
  return url?.protocol === "http:" && !isPrivateHost(url.hostname);
}

function isPrivateHost(host: string): boolean {
  if (host === "localhost" || host.endsWith(".localhost") || host.endsWith(".local")) return true;
  if (/^\[(::1|f[cd]|fe[89ab])/.test(host)) return true;
  const parts = host.split(".").map(Number);
  if (parts.length !== 4 || parts.some(Number.isNaN)) return false;
  const [first = 0, second = 0] = parts;
  return (
    first === 10 ||
    first === 127 ||
    (first === 172 && second >= 16 && second < 32) ||
    (first === 192 && second === 168) ||
    // Tailscale and other shared address space.
    (first === 100 && second >= 64 && second < 128)
  );
}
