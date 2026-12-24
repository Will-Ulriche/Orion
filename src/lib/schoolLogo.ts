import { GState, type jsPDF } from 'jspdf';

/** Format d'image reconnu par jsPDF pour une data-URI. */
export type PdfImageFormat = 'PNG' | 'JPEG' | 'WEBP';

/** Extrait le sous-type MIME d'une data-URI image ('' si absent). */
export function dataUriMime(dataUrl: string): string {
  return /^data:image\/([a-z0-9.+-]+)[;,]/i.exec(dataUrl)?.[1]?.toLowerCase() ?? '';
}

/** Retourne le format jsPDF correspondant à une data-URI image. */
export function pdfImageFormat(dataUrl: string): PdfImageFormat | undefined {
  const mime = dataUriMime(dataUrl);
  if (mime === 'png') return 'PNG';
  if (mime === 'jpeg' || mime === 'jpg') return 'JPEG';
  if (mime === 'webp') return 'WEBP';
  return undefined;
}

const pngCache = new Map<string, string>();

export function clearSchoolLogoCache(): void {
  pngCache.clear();
}

if (typeof window !== 'undefined') {
  window.addEventListener('orion:school-settings-updated', clearSchoolLogoCache);
  window.addEventListener('orion:school-changed', clearSchoolLogoCache);
  window.addEventListener('orion:sync-completed', clearSchoolLogoCache);
}

/**
 * Convertit un logo WebP (ou autre format navigateur) en PNG via canvas pour
 * que jsPDF et pdf-lib préservent la transparence et décodent toujours l'image
 * sans erreur. Les data-URI PNG et JPEG sont renvoyées telles quelles.
 */
export async function prepareLogoForPdf(dataUrl?: string | null): Promise<string> {
  const value = (dataUrl ?? '').trim();
  if (!value) return '';

  const mime = dataUriMime(value);
  if (mime === 'png' || mime === 'jpeg' || mime === 'jpg') return value;

  const cached = pngCache.get(value);
  if (cached) return cached;

  if (typeof document === 'undefined' || typeof Image === 'undefined') {
    return value;
  }

  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.crossOrigin = 'anonymous';
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error('Logo illisible'));
      el.src = value;
    });
    const width = img.naturalWidth || img.width;
    const height = img.naturalHeight || img.height;
    if (!width || !height) return '';

    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return value;
    ctx.drawImage(img, 0, 0);
    const png = canvas.toDataURL('image/png');
    if (dataUriMime(png) !== 'png') return value;
    pngCache.set(value, png);
    return png;
  } catch {
    return '';
  }
}

/**
 * Pose un logo en conservant son ratio dans [x, y, w, h] ; ne bloque jamais
 * la génération du PDF si l'image est absente ou illisible.
 */
export function addLogoImageSafe(
  doc: jsPDF,
  dataUrl: string | null | undefined,
  x: number,
  y: number,
  w: number,
  h: number,
): boolean {
  const value = (dataUrl ?? '').trim();
  if (!value) return false;
  try {
    const props = doc.getImageProperties(value);
    const ratio = Math.min(w / props.width, h / props.height);
    const finalW = props.width * ratio;
    const finalH = props.height * ratio;
    const format = pdfImageFormat(value) || (props.fileType as PdfImageFormat | undefined) || 'PNG';
    doc.addImage(
      value,
      format,
      x + (w - finalW) / 2,
      y + (h - finalH) / 2,
      finalW,
      finalH,
      undefined,
      'FAST',
    );
    return true;
  } catch {
    return false;
  }
}

/**
 * Pose le logo de l'établissement en filigrane (opacité réduite) en
 * conservant son ratio dans [x, y, w, h]. L'état graphique est sauvegardé
 * et restauré pour ne jamais affecter les tracés suivants.
 */
export function addWatermarkImageSafe(
  doc: jsPDF,
  dataUrl: string | null | undefined,
  x: number,
  y: number,
  w: number,
  h: number,
  opacity = 0.12,
): boolean {
  const value = (dataUrl ?? '').trim();
  if (!value) return false;
  let saved = false;
  try {
    if (typeof doc.saveGraphicsState === 'function' && typeof doc.setGState === 'function') {
      doc.saveGraphicsState();
      saved = true;
      doc.setGState(new GState({ opacity }));
    }
    return addLogoImageSafe(doc, value, x, y, w, h);
  } catch {
    return false;
  } finally {
    if (saved && typeof doc.restoreGraphicsState === 'function') {
      try { doc.restoreGraphicsState(); } catch { /* ignoré */ }
    }
  }
}
