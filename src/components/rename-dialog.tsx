import { useState } from "react";
import { Button } from "./ui/button";
import {
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { Input } from "./ui/input";

function validateName(name: string, hasPath: boolean) {
  if (!name.trim()) return hasPath ? "Enter a file name." : "Enter a tab name.";
  if (!hasPath) return;
  if (/[<>:"/\\|?*\x00-\x1f]/.test(name)) return "The file name contains invalid characters.";
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9]) *(\.|$)/i.test(name)) {
    return "This file name is reserved by the system.";
  }
  if (/[ .]$/.test(name)) return "A file name cannot end with a space or dot.";
}

export const RenameTabDialog = ({
  name: initialName,
  hasPath,
  onSubmit,
}: {
  name?: string;
  hasPath: boolean;
  onSubmit: (name: string) => void;
}) => {
  const [name, setName] = useState(initialName || "");
  const nextName = hasPath ? name : name.trim();
  const error = validateName(nextName, hasPath);

  return (
    <DialogContent onOpenAutoFocus={() => setName(initialName || "")}>
      <DialogHeader>
        <DialogTitle>{hasPath ? "Rename File" : "Rename Tab"}</DialogTitle>
      </DialogHeader>

      <label className="flex flex-col gap-2 text-xs">
        {hasPath ? "File name" : "Tab name"}
        <Input
          value={name}
          className="text-xs!"
          aria-invalid={!!error}
          onChange={(event) => setName(event.currentTarget.value)}
        />
        {error && <span className="text-destructive">{error}</span>}
      </label>

      <DialogFooter>
        <DialogClose asChild>
          <Button
            className="text-xs"
            disabled={!!error || nextName === initialName}
            onClick={() => onSubmit(nextName)}
          >
            Rename
          </Button>
        </DialogClose>
        <DialogClose asChild>
          <Button variant="outline" className="text-xs">
            Cancel
          </Button>
        </DialogClose>
      </DialogFooter>
    </DialogContent>
  );
};
