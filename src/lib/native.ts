import type { RemoteId } from "./projects";
import { invoke, isTauri } from "@tauri-apps/api/core";
export { productName as APP_NAME } from "../../src-tauri/tauri.conf.json";

type AppInfo = {
  version: string;
  platform: string;
  profile: "sample" | "local" | "liveDev" | "release";
};
export const desktop = {
  available: isTauri,
  info: () => invoke<AppInfo>("app_info"),
};

export type Discovery = {
  site?: string;
  workspace?: string;
  host?: string;
  account: { id: RemoteId; login: string };
  repositories: {
    id: RemoteId;
    full_name: string;
    display_name?: string;
    private: boolean;
    archived: boolean;
    description: string | null;
  }[];
};

export function discoveryHost(data: Discovery) {
  return data.host ?? data.site ?? "github.com";
}

function connection(provider: "github" | "gitlab" | "plane") {
  return {
    discover: () => invoke<Discovery | null>("provider_discover", { provider }),
    retryCredentials: () =>
      invoke<string | null>("retry_credentials", { provider }),
    disconnect: () => invoke<void>("provider_disconnect", { provider }),
  };
}

export const github = {
  ...connection("github"),
  connectCli: () =>
    invoke<Discovery>("provider_connect_cli", { provider: "github" }),
  connect: (token: string) =>
    invoke<Discovery>("provider_connect", { provider: "github", token }),
};
export const gitlab = {
  ...connection("gitlab"),
  connectCli: (site: string) =>
    invoke<Discovery>("provider_connect_cli", { provider: "gitlab", site }),
  connect: (token: string, site: string) =>
    invoke<Discovery>("provider_connect", { provider: "gitlab", token, site }),
};

export const plane = {
  ...connection("plane"),
  connect: (token: string, site: string, workspace: string) =>
    invoke<Discovery>("provider_connect", {
      provider: "plane",
      token,
      site,
      workspace,
    }),
};
export const connections = { GitHub: github, GitLab: gitlab, Plane: plane };

export function isCredentialError(
  error: unknown,
): error is { credentials: string } {
  return (
    typeof error === "object" &&
    error !== null &&
    "credentials" in error &&
    typeof error.credentials === "string"
  );
}

export function isSiteDiscoveryError(
  error: unknown,
): error is { site: string; workspace?: string; message: string } {
  return (
    typeof error === "object" &&
    error !== null &&
    "site" in error &&
    typeof error.site === "string" &&
    (!("workspace" in error) || typeof error.workspace === "string") &&
    "message" in error &&
    typeof error.message === "string"
  );
}
