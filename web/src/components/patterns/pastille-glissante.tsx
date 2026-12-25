"use client";

import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Pastille posée sous le choix courant d'une piste (`relative`) : elle glisse de
 * l'ancien au nouveau. Décorative ; l'état choisi est porté par la commande.
 */
export function PastilleGlissante({
  selecteur,
  cle,
  className,
}: {
  /** Désigne l'élément choisi dans la piste. */
  selecteur: string;
  /** Change quand le choix change. */
  cle: unknown;
  className?: string;
}) {
  const ref = React.useRef<HTMLSpanElement>(null);
  React.useLayoutEffect(() => {
    const pastille = ref.current;
    const piste = pastille?.parentElement;
    if (!pastille || !piste) return;
    const placer = () => {
      const choisi = piste.querySelector<HTMLElement>(selecteur);
      pastille.style.opacity = choisi ? "1" : "0";
      if (!choisi) return;
      pastille.style.width = `${choisi.offsetWidth}px`;
      pastille.style.height = `${choisi.offsetHeight}px`;
      pastille.style.transform = `translate(${choisi.offsetLeft}px, ${choisi.offsetTop}px)`;
    };
    placer();
    // La première position se prend sans glisser.
    const image = requestAnimationFrame(() => {
      pastille.dataset.prete = "";
    });
    if (typeof ResizeObserver === "undefined") {
      return () => cancelAnimationFrame(image);
    }
    const observateur = new ResizeObserver(placer);
    observateur.observe(piste);
    return () => {
      cancelAnimationFrame(image);
      observateur.disconnect();
    };
  }, [selecteur, cle]);
  return (
    <span
      ref={ref}
      aria-hidden="true"
      className={cn(
        "pointer-events-none absolute top-0 left-0 rounded-full opacity-0 ease-out data-prete:transition-[transform,width] data-prete:duration-240",
        className,
      )}
    />
  );
}
