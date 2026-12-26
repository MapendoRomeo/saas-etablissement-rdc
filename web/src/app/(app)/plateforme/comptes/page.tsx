import type { Metadata } from "next";
import { EcranComptes } from "@/features/plateforme/comptes";

export const metadata: Metadata = {
  title: "Comptes de la plateforme",
  description: "Qui administre la plateforme et tient ses comptes.",
};

export default function Page() {
  return <EcranComptes />;
}
