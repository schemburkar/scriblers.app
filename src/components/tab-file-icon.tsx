import { FileCodeIcon, FileIcon, FileJsonIcon } from "lucide-react";
import { cn } from "@/lib/utils";
import { groupColors, type GroupColor } from "@/lib/tab-groups";

export function TabFileIcon({ name, color, className }: {
  name: string;
  color?: GroupColor;
  className?: string;
}) {
  const Icon = name.endsWith(".json") ? FileJsonIcon : name.endsWith(".xml") ? FileCodeIcon : FileIcon;
  return (
    <Icon
      aria-hidden="true"
      className={cn(className, color && [
        groupColors[color],
        "[&>:first-child]:fill-current [&>:nth-child(2)]:[stroke:color-mix(in_srgb,currentColor_75%,#334155)] [&>:nth-child(n+3)]:stroke-slate-700",
      ])}
    />
  );
}
