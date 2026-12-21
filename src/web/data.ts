import { version } from "../../src-tauri/tauri.conf.json";

export const repository = "https://github.com/schemburkar/scriblers.app";
export const latestRelease = repository + "/releases/latest";
export const windowsInstaller = `${repository}/releases/download/v${version}/Scriblers_${version}_x64_en-US.msi`;
