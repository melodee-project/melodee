/** Two-character initials used when an account has no custom avatar. */
export function avatarInitials(displayName: string): string {
  const parts = displayName.trim().split(/\s+/).filter(Boolean);
  const first = parts[0] ?? "";
  if (parts.length === 0) return "?";
  if (parts.length === 1) return first.slice(0, 2).toUpperCase();
  return `${first.charAt(0)}${(parts.at(-1) ?? "").charAt(0)}`.toUpperCase();
}
