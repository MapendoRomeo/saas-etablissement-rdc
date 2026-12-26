import { relayerRenvoi } from "@/features/demandes/relais";

/** Renvoi du lien de suivi, par e-mail seulement, sans session (UX-PLT-02). */
export async function POST(request: Request): Promise<Response> {
  return relayerRenvoi(request);
}
