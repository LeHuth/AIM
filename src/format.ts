import type { UpdateSource } from "./types";

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function formatDate(unixSeconds: number): string {
  return dateFormat.format(new Date(unixSeconds * 1000));
}

export function sourceLabel(source: UpdateSource | null): string {
  if (!source) return "None";
  return source.type === "github" ? `GitHub ${source.owner}/${source.repo}` : source.url;
}
