/**
 * GPG signature verification status for a commit/tag (Original: `%G?` format in `git log`, decoded
 * by `GpgService`). One-letter git codes: G/B/U/X/Y/R/E/N mapped to named states.
 */
export type GpgSignatureStatus =
  | "good"
  | "bad"
  | "unknown-key"
  | "expired-signature"
  | "expired-key"
  | "revoked-key"
  | "error"
  | "no-signature";

export interface GpgInfo {
  readonly status: GpgSignatureStatus;
  readonly signerName: string | undefined;
  readonly signerKey: string | undefined;
}

/** Maps git's single-letter `%G?` code to a {@link GpgSignatureStatus}. */
export function parseGpgSignatureStatusCode(code: string): GpgSignatureStatus {
  switch (code) {
    case "G":
      return "good";
    case "B":
      return "bad";
    case "U":
      return "unknown-key";
    case "X":
      return "expired-signature";
    case "Y":
      return "expired-key";
    case "R":
      return "revoked-key";
    case "E":
      return "error";
    case "N":
    default:
      return "no-signature";
  }
}
