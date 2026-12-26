import type { Metadata } from "next";
import { ListeFamilles } from "@/features/eleves/liste-familles";

/* Familles : tuteurs, enfants et accès (US-07-03, UX-STD-06). */

export const metadata: Metadata = {
  title: "Familles",
  description: "Retrouvez les tuteurs, leurs enfants et leur accès.",
};

export default function FamillesPage() {
  return <ListeFamilles />;
}
