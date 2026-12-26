"use client";

import * as React from "react";
import * as SwitchPrimitive from "@radix-ui/react-switch";
import { cn } from "@/lib/utils";

/** Interrupteur en capsule (Radix Switch) — états coché, désactivé, focus. */
export function Switch({
  className,
  ...props
}: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn(
        [
          "peer relative inline-flex h-7 w-12 shrink-0 cursor-pointer items-center rounded-full bg-bordure-champ transition-colors after:absolute after:-inset-2",
          "disabled:cursor-not-allowed disabled:opacity-50",
          "data-[state=checked]:bg-bouton",
        ].join(" "),
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb className="pointer-events-none block size-5.5 translate-x-0.75 rounded-full bg-pouce shadow-posee transition-transform duration-200 ease-ressort data-[state=checked]:translate-x-5.75" />
    </SwitchPrimitive.Root>
  );
}
