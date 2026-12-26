import type { Metadata } from "next";
import { EcranMessages } from "@/features/plateforme/messages";

export const metadata: Metadata = {
  title: "Messages aux écoles",
  description: "Prévenir les écoles d'une panne ou d'une maintenance.",
};

export default function Page() {
  return <EcranMessages />;
}
