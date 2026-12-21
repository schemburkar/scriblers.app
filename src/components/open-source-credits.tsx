import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRightFromSquareIcon } from "lucide-react";
import { useState } from "react";
import credits from "virtual:open-source-credits.json";

export function OpenSourceCredits() {
  const [error, setError] = useState("");

  return (
    <div className="rounded-md border px-3">
      <ul className="max-h-[45dvh] divide-y overflow-y-auto text-xs">
        {credits.map(({ name, version, license, url }) => (
          <li key={url} className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 py-2">
            <a
              href={url}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 underline-offset-2 hover:underline"
              onClick={(event) => {
                event.preventDefault();
                setError("");
                void openUrl(url).catch(() => setError(`Could not open ${name}.`));
              }}
            >
              {name}
              <ArrowUpRightFromSquareIcon className="size-3" aria-hidden="true" />
            </a>
            <span className="text-muted-foreground">{[version, license].filter(Boolean).join(" · ")}</span>
          </li>
        ))}
      </ul>
      {error && <p role="status" className="pb-2 text-xs text-destructive">{error}</p>}
    </div>
  );
}
