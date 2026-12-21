/// <reference types="vite/client" />
declare const __IS_WEB__: boolean;

declare module "virtual:open-source-credits.json" {
  const credits: {
    name: string;
    version?: string;
    license?: string;
    url: string;
  }[];
  export default credits;
}
