/**
 * Côté enregistré, en pixels : net sur une fiche et à l'impression, une dizaine de
 * kilo-octets. Un appel en affiche soixante, souvent sur un réseau lent.
 */
const COTE = 256;

/**
 * Photo carrée, en JPEG, sous forme d'adresse `data:`. `position` va de 0 (haut ou
 * gauche) à 1 : elle place le carré sur le plus grand côté. Le lieu et l'appareil de
 * la prise de vue ne passent pas dans la copie.
 */
export async function recadrer(
  fichier: Blob,
  position: number,
): Promise<string> {
  const image = await createImageBitmap(fichier);
  try {
    const cote = Math.min(image.width, image.height);
    const toile = document.createElement("canvas");
    toile.width = COTE;
    toile.height = COTE;
    const dessin = toile.getContext("2d");
    if (!dessin) throw new Error("dessin indisponible");
    // Sans fond, un PNG transparent deviendrait noir en JPEG.
    dessin.fillStyle = "white";
    dessin.fillRect(0, 0, COTE, COTE);
    dessin.drawImage(
      image,
      (image.width - cote) * position,
      (image.height - cote) * position,
      cote,
      cote,
      0,
      0,
      COTE,
      COTE,
    );
    return toile.toDataURL("image/jpeg", 0.85);
  } finally {
    image.close();
  }
}
