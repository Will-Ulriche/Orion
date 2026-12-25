import { jsPDF } from 'jspdf';

export interface ReceiptSchoolInfo {
  name: string;
  short_name: string;
  ministry_name: string;
  address: string;
  city: string;
  country: string;
  phone: string;
  email: string;
  website: string;
  registration_number: string;
  logo_url: string;
  stamp_url: string;
  signature_url: string;
  head_title: string;
  head_name: string;
  slogan: string;
  currency: string;
}

export interface ReceiptPayment {
  receipt_number: string;
  amount: number;
  payment_date: string;
  payment_method: string;
  reference: string | null;
  notes: string | null;
  status: string;
  cancel_reason: string | null;
  fee_name: string | null;
  fee_type_label: string;
  fee_due_date: string | null;
  fee_expected: number | null;
}

export interface ReceiptStudent {
  last_name: string;
  first_name: string;
  class_name: string;
  matricule: string | null;
}

export interface ReceiptTotals {
  total_due: number;
  total_paid: number;
  remaining_balance: number;
  status: string;
}

const GREEN: [number, number, number] = [43, 182, 115];
const GREEN_LIGHT: [number, number, number] = [230, 248, 238];
const GREEN_SOFT: [number, number, number] = [244, 251, 247];
const GREEN_BORDER: [number, number, number] = [183, 228, 199];
const GREEN_DARK: [number, number, number] = [21, 128, 61];
const RED_STAMP: [number, number, number] = [185, 28, 28];
const RED_FILL: [number, number, number] = [254, 226, 226];
const INK: [number, number, number] = [30, 41, 59];
const TEXT: [number, number, number] = [51, 51, 51];
const MUTED: [number, number, number] = [85, 85, 85];
const DOT_LINE: [number, number, number] = [170, 170, 170];

const PAGE_W = 210;   // A5 paysage : largeur 210 mm
const PAGE_H = 148;   // A5 paysage : hauteur 148 mm
const SPLIT_X = 79;   // Volet gauche (Copie bureau) : 79 mm · Volet droit (Client) : 131 mm

const UNITS = [
  'zéro', 'un', 'deux', 'trois', 'quatre', 'cinq', 'six', 'sept', 'huit', 'neuf',
  'dix', 'onze', 'douze', 'treize', 'quatorze', 'quinze', 'seize',
  'dix-sept', 'dix-huit', 'dix-neuf',
];
const TENS = ['', '', 'vingt', 'trente', 'quarante', 'cinquante', 'soixante', 'soixante', 'quatre-vingt', 'quatre-vingt'];
const SCALES = [
  { one: 'million', many: 'millions' },
  { one: 'milliard', many: 'milliards' },
  { one: 'billion', many: 'billions' },
];

function under100(n: number): string {
  if (n < 20) return UNITS[n];
  const t = Math.floor(n / 10);
  const r = n % 10;
  if (t === 7 || t === 9) {
    if (r === 0) return `${t === 7 ? 'soixante' : 'quatre-vingt'}-dix`;
    if (r === 1) return `${t === 7 ? 'soixante et onze' : 'quatre-vingt-onze'}`;
    return `${t === 7 ? 'soixante' : 'quatre-vingt'}-${UNITS[r + 10]}`;
  }
  if (r === 0) return t === 8 ? 'quatre-vingts' : TENS[t];
  if (r === 1) return `${TENS[t]} et un`;
  return `${TENS[t]}-${UNITS[r]}`;
}

function under1000(n: number): string {
  const h = Math.floor(n / 100);
  const rest = n % 100;
  const parts: string[] = [];
  if (h > 0) {
    if (h === 1) parts.push('cent');
    else parts.push(`${UNITS[h]} cent${rest === 0 ? 's' : ''}`);
  }
  if (rest > 0) parts.push(under100(rest));
  return parts.join(' ');
}

function integerToFrench(n: number): string {
  if (n === 0) return 'zéro';
  const groups: number[] = [];
  let rest = n;
  while (rest > 0) {
    groups.push(rest % 1000);
    rest = Math.floor(rest / 1000);
  }
  const parts: string[] = [];
  for (let i = groups.length - 1; i >= 0; i--) {
    const g = groups[i];
    if (g === 0) continue;
    // groups[0] est le groupe des unités : l'échelle suit donc l'index du tableau.
    const scaleIdx = i;
    const words = under1000(g);
    if (scaleIdx === 0) {
      parts.push(words);
    } else if (scaleIdx === 1) {
      parts.push(g === 1 ? 'mille' : `${words} mille`);
    } else {
      const s = SCALES[scaleIdx - 2];
      if (!s) continue;
      parts.push(`${words} ${g === 1 ? s.one : s.many}`);
    }
  }
  return parts.join(' ');
}

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

export function amountToFrenchWords(cents: number, currency: string): string {
  const negative = cents < 0;
  const abs = Math.abs(Math.round(cents));
  const major = Math.floor(abs / 100);
  const minor = abs % 100;
  const majorWords = capitalize(integerToFrench(major));
  const minorWords = integerToFrench(minor);
  const unit = currency === 'XOF' ? 'F CFA' : currency;
  let out = `${majorWords} ${unit}`;
  if (minor > 0) out += ` et ${minorWords} centimes`;
  return negative ? `moins ${out}` : out;
}

export function formatDate(d: string | null | undefined): string {
  if (!d) return '—';
  const [y, m, day] = d.split('-');
  if (!y || !m || !day) return d;
  return `${day}/${m}/${y}`;
}

export function formatMoney(cents: number, currency: string): string {
  const value = (cents / 100).toLocaleString('fr-FR', {
    minimumFractionDigits: 0,
    maximumFractionDigits: currency === 'XOF' ? 0 : 2,
  });
  const unit = currency === 'XOF' ? 'F CFA' : currency;
  return `${value} ${unit}`;
}

/** Normalise les espaces fines (fr-FR) et caractères typographiques pour jsPDF (WinAnsi). */
function pdfText(s: string): string {
  return (s || '')
    .replace(/[\u00A0\u202F]/g, ' ')
    .replace(/[\u2018\u2019\u201A]/g, "'")
    .replace(/[\u201C\u201D\u201E]/g, '"')
    .replace(/[\u2013\u2014]/g, '-')
    .replace(/\u2022/g, '-')
    .replace(/\u2026/g, '...');
}

function drawPillMeta(
  doc: jsPDF,
  x: number,
  y: number,
  totalW: number,
  label: string,
  value: string,
  pillW: number,
  h = 5.6,
  fontSize = 6.8,
) {
  const safeVal = pdfText(value);
  // Champ vert clair (à droite, chevauche légèrement la pilule)
  doc.setFillColor(...GREEN_LIGHT);
  doc.roundedRect(x + pillW - 3, y, totalW - pillW + 3, h, h / 2, h / 2, 'F');
  // Pilule verte (label)
  doc.setFillColor(...GREEN);
  doc.roundedRect(x, y, pillW, h, h / 2, h / 2, 'F');
  doc.setFont('helvetica', 'bold');
  doc.setFontSize(fontSize);
  doc.setTextColor(255, 255, 255);
  doc.text(pdfText(label), x + pillW / 2, y + h / 2 + fontSize * 0.125, { align: 'center' });
  // Valeur ajustée pour tenir sur une seule ligne
  const maxValW = totalW - pillW - 2.8;
  let s = fontSize;
  doc.setFontSize(s);
  while (s > 5.0 && doc.getTextWidth(safeVal) > maxValW) {
    s -= 0.25;
    doc.setFontSize(s);
  }
  doc.setTextColor(17, 17, 17);
  doc.text(safeVal, x + pillW + 1.5, y + h / 2 + s * 0.125);
}

function drawDottedRow(
  doc: jsPDF,
  x: number,
  y: number,
  w: number,
  label: string,
  value: string,
  fontSize = 8,
  maxLines = 1,
): number {
  doc.setFont('helvetica', 'normal');
  doc.setFontSize(fontSize);
  doc.setTextColor(...TEXT);
  const safeLabel = pdfText(label);
  doc.text(safeLabel, x, y);
  const labelW = doc.getTextWidth(safeLabel) + 2;
  const lineX = x + labelW;
  const lineW = Math.max(10, w - labelW);

  doc.setFont('helvetica', 'bold');
  doc.setTextColor(17, 17, 17);
  const safeValue = pdfText(value);
  const wrapped = (doc.splitTextToSize(safeValue, lineW - 2) as string[]).slice(0, maxLines);
  const lineH = fontSize * 0.48;

  doc.setDrawColor(...DOT_LINE);
  doc.setLineWidth(0.25);
  doc.setLineDashPattern([0.5, 0.7], 0);
  if (wrapped.length === 0) {
    doc.line(lineX, y + 0.9, x + w, y + 0.9);
    doc.setLineDashPattern([], 0);
    return y + lineH;
  }
  wrapped.forEach((line, idx) => {
    const ly = y + idx * lineH;
    doc.text(line, lineX + 1.2, ly);
    doc.line(lineX, ly + 0.9, x + w, ly + 0.9);
  });
  doc.setLineDashPattern([], 0);
  return y + (wrapped.length - 1) * lineH;
}

function drawCheckbox(
  doc: jsPDF,
  x: number,
  y: number,
  size: number,
  checked: boolean,
  label: string,
  fontSize = 6.2,
): number {
  doc.setDrawColor(102, 102, 102);
  doc.setLineWidth(0.25);
  doc.setFillColor(255, 255, 255);
  doc.rect(x, y - size + 0.6, size, size, 'FD');
  if (checked) {
    doc.setDrawColor(...GREEN);
    doc.setLineWidth(0.5);
    doc.line(x + size * 0.18, y - size * 0.42 + 0.6, x + size * 0.42, y - size * 0.16 + 0.6);
    doc.line(x + size * 0.42, y - size * 0.16 + 0.6, x + size * 0.85, y - size * 0.8 + 0.6);
  }
  doc.setFont('helvetica', 'normal');
  doc.setFontSize(fontSize);
  doc.setTextColor(...TEXT);
  const safeLabel = pdfText(label);
  doc.text(safeLabel, x + size + 1.2, y);
  return size + 1.2 + doc.getTextWidth(safeLabel);
}

function drawRotatedStamp(
  doc: jsPDF,
  cx: number,
  cy: number,
  w: number,
  h: number,
  angleDeg: number,
  label: string,
  color: [number, number, number],
  fillColor?: [number, number, number],
) {
  const rad = (-angleDeg * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const rot = (dx: number, dy: number): [number, number] => [
    cx + dx * cos - dy * sin,
    cy + dx * sin + dy * cos,
  ];
  const drawRect = (rw: number, rh: number, lw: number, fill: boolean) => {
    const p1 = rot(-rw / 2, -rh / 2);
    const p2 = rot(rw / 2, -rh / 2);
    const p3 = rot(rw / 2, rh / 2);
    const p4 = rot(-rw / 2, rh / 2);
    doc.setDrawColor(...color);
    doc.setLineWidth(lw);
    if (fill && fillColor) doc.setFillColor(...fillColor);
    doc.lines(
      [
        [p2[0] - p1[0], p2[1] - p1[1]],
        [p3[0] - p2[0], p3[1] - p2[1]],
        [p4[0] - p3[0], p4[1] - p3[1]],
      ],
      p1[0],
      p1[1],
      [1, 1],
      fill ? 'FD' : 'S',
      true,
    );
  };
  drawRect(w, h, 0.65, Boolean(fillColor));
  drawRect(w - 2.2, h - 2.2, 0.25, false);

  doc.setFont('helvetica', 'bold');
  doc.setFontSize(10.5);
  doc.setTextColor(...color);
  // Centrage approximatif de la ligne de base après rotation
  const [tx, ty] = rot(0, 1.3);
  doc.text(pdfText(label), tx, ty, { align: 'center', angle: angleDeg });
}

export interface BuildReceiptOptions {
  school: ReceiptSchoolInfo;
  student: ReceiptStudent;
  payment: ReceiptPayment;
  totals: ReceiptTotals;
  academicYearName: string;
  printedBy: string;
}

export function buildReceiptPdf(opts: BuildReceiptOptions): jsPDF {
  const { school, student, payment, totals, academicYearName } = opts;
  const currency = school.currency || 'XOF';
  const cancelled = payment.status === 'CANCELLED';

  const amountFormatted = formatMoney(payment.amount, currency);
  const amountWords = amountToFrenchWords(payment.amount, currency);
  const totalDueFormatted = formatMoney(totals?.total_due ?? 0, currency);
  const totalPaidFormatted = formatMoney(totals?.total_paid ?? 0, currency);
  const remainingValue = Math.max(0, totals?.remaining_balance ?? 0);
  const remainingFormatted = formatMoney(remainingValue, currency);
  const isSettled = (totals?.total_due ?? 0) > 0 && remainingValue <= 0 && !cancelled;
  const dateFormatted = formatDate(payment.payment_date);

  const studentFullName = `${student.last_name || ''} ${student.first_name || ''}`.trim();
  const studentAddress = (student as { address?: string }).address || school.address || school.city || school.country || '—';
  const className = student.class_name || 'Sans classe';
  const schoolName = pdfText(school.name || 'ÉTABLISSEMENT SCOLAIRE');
  const schoolAddress = pdfText(school.address || school.city || '—');
  const schoolPhone = pdfText(school.phone || '—');
  const schoolEmail = pdfText(school.email || '—');
  const receiptNumber = payment.receipt_number || 'N/A';

  let feeTitle = payment.fee_name || payment.fee_type_label || 'Frais de scolarité';
  if (payment.reference) feeTitle += ` · Réf: ${payment.reference}`;
  if (academicYearName && academicYearName !== '—') feeTitle += ` (${academicYearName})`;

  const method = (payment.payment_method || '').toUpperCase();
  const isEspeces = method.includes('ESPECE');
  const isCheque = method.includes('CHEQUE');
  const isMobile = method.includes('MOBILE');
  const isVirement = method.includes('VIREMENT') || method.includes('CARTE') || (!isEspeces && !isCheque && !isMobile);

  const doc = new jsPDF({ unit: 'mm', format: 'a5', orientation: 'landscape' });
  doc.setProperties({
    title: `Reçu ${receiptNumber}`,
    subject: `Paiement de ${studentFullName}`,
  });

  // Fond blanc exact A5 Paysage (210 × 148 mm)
  doc.setFillColor(255, 255, 255);
  doc.rect(0, 0, PAGE_W, PAGE_H, 'F');

  // Ligne de découpe pointillée (79 mm / 131 mm)
  doc.setDrawColor(153, 153, 153);
  doc.setLineWidth(0.3);
  doc.setLineDashPattern([1.5, 1.5], 0);
  doc.line(SPLIT_X, 0, SPLIT_X, PAGE_H);
  doc.setLineDashPattern([], 0);

  // ═══════════════════ VOLET GAUCHE : COPIE BUREAU (79 mm) ═══════════════════
  const ox = 5.5;
  const ow = SPLIT_X - 10; // 69 mm

  doc.setFont('helvetica', 'bold');
  doc.setFontSize(9);
  doc.setTextColor(...INK);
  const oNameLines = doc.splitTextToSize(schoolName, ow - 18) as string[];
  doc.text(oNameLines.slice(0, 2), ox, 9.5);

  doc.setFontSize(13);
  doc.setTextColor(...GREEN);
  doc.text('REÇU', ox + ow, 10, { align: 'right' });

  doc.setFont('helvetica', 'normal');
  doc.setFontSize(6.4);
  doc.setTextColor(...MUTED);
  const oInfoY = 9.5 + Math.min(oNameLines.length, 2) * 3.6 + 1;
  doc.text(doc.splitTextToSize(`Adresse : ${schoolAddress}`, ow) as string[], ox, oInfoY);
  doc.text(doc.splitTextToSize(`E-mail : ${schoolEmail}`, ow) as string[], ox, oInfoY + 3.1);
  doc.text(doc.splitTextToSize(`Téléphone : ${schoolPhone}`, ow) as string[], ox, oInfoY + 6.2);

  drawPillMeta(doc, ox, 27, ow, 'N° de reçu', receiptNumber, 17.5, 5.5, 6.4);
  drawPillMeta(doc, ox, 34, ow, 'Date', dateFormatted, 13, 5.5, 6.4);

  // Cadre vert Copie bureau
  const oBoxY = 47;
  const oBoxH = 95;
  doc.setDrawColor(...GREEN);
  doc.setLineWidth(0.5);
  doc.roundedRect(ox, oBoxY, ow, oBoxH, 3.2, 3.2, 'S');

  // Étiquette « Copie bureau »
  const oTagW = 34;
  const oTagH = 6.8;
  doc.setFillColor(...GREEN);
  doc.roundedRect(ox + (ow - oTagW) / 2, oBoxY - oTagH / 2, oTagW, oTagH, oTagH / 2, oTagH / 2, 'F');
  doc.setFont('helvetica', 'bold');
  doc.setFontSize(8.8);
  doc.setTextColor(255, 255, 255);
  doc.text('Copie bureau', ox + ow / 2, oBoxY + 1.1, { align: 'center' });

  const oInnerX = ox + 3.5;
  const oInnerW = ow - 7;
  let oy = oBoxY + 11;
  oy = drawDottedRow(doc, oInnerX, oy, oInnerW, 'Nom', studentFullName, 7.6, 1) + 8;
  oy = drawDottedRow(doc, oInnerX, oy, oInnerW, 'Adresse', studentAddress, 7.6, 1) + 8;
  oy = drawDottedRow(doc, oInnerX, oy, oInnerW, 'Montant', amountFormatted, 7.6, 1) + 8;
  oy = drawDottedRow(doc, oInnerX, oy, oInnerW, 'En lettres', amountWords, 7.6, 2) + 8;
  drawDottedRow(doc, oInnerX, oy, oInnerW, 'Au titre de', feeTitle, 7.6, 2);

  // Cases à cocher en grille 2×2
  const oCbY1 = oBoxY + oBoxH - 21;
  const oCbY2 = oBoxY + oBoxH - 16;
  drawCheckbox(doc, oInnerX, oCbY1, 2.6, isEspeces, 'ESPÈCES', 5.8);
  drawCheckbox(doc, oInnerX + oInnerW / 2, oCbY1, 2.6, isCheque, 'CHÈQUE', 5.8);
  drawCheckbox(doc, oInnerX, oCbY2, 2.6, isMobile, 'MOBILE MONEY', 5.8);
  drawCheckbox(doc, oInnerX + oInnerW / 2, oCbY2, 2.6, isVirement, 'VIREMENT / CARTE', 5.8);

  // Signature autorisée
  const oSigW = 33;
  const oSigX = oInnerX + oInnerW - oSigW;
  const oSigY = oBoxY + oBoxH - 6.5;
  doc.setDrawColor(120, 120, 120);
  doc.setLineWidth(0.25);
  doc.line(oSigX, oSigY, oSigX + oSigW, oSigY);
  doc.setFont('helvetica', 'normal');
  doc.setFontSize(6.5);
  doc.setTextColor(...TEXT);
  doc.text('Signature autorisée', oSigX + oSigW / 2, oSigY + 3.2, { align: 'center' });

  // ═══════════════════ VOLET DROIT : REÇU CLIENT (131 mm) ═══════════════════
  const cx = SPLIT_X + 5.5;
  const cw = PAGE_W - SPLIT_X - 11; // 120 mm

  doc.setFont('helvetica', 'bold');
  doc.setFontSize(15);
  doc.setTextColor(...GREEN);
  doc.text('REÇU', cx, 11.2);

  drawPillMeta(doc, cx + 21, 6.8, 56, 'N° de reçu', receiptNumber, 18.5, 5.8, 6.7);
  drawPillMeta(doc, cx + 80, 6.8, 40, 'Date', dateFormatted, 13.5, 5.8, 6.7);

  // Nom de l'établissement (centré) + encadré Montant en chiffres
  const amtW = 45;
  const amtH = 13.5;
  const amtX = cx + cw - amtW;
  const amtY = 17;

  doc.setFont('helvetica', 'bold');
  let nameSize = 12.5;
  doc.setFontSize(nameSize);
  const maxNameW = cw - amtW - 6;
  while (nameSize > 8 && doc.getTextWidth(schoolName) > maxNameW) {
    nameSize -= 0.4;
    doc.setFontSize(nameSize);
  }
  doc.setTextColor(...INK);
  doc.text(schoolName, cx + maxNameW / 2, amtY + amtH / 2 + 1.5, { align: 'center' });

  doc.setDrawColor(...GREEN);
  doc.setLineWidth(0.5);
  doc.roundedRect(amtX, amtY, amtW, amtH, 2.2, 2.2, 'S');
  doc.setFont('helvetica', 'bold');
  doc.setFontSize(6.4);
  doc.setTextColor(...GREEN);
  doc.text('Montant en chiffres', amtX + 2.8, amtY + 4.4);
  doc.setFontSize(10.5);
  doc.setTextColor(17, 17, 17);
  const amtText = pdfText(amountFormatted);
  let amtFont = 10.5;
  while (amtFont > 7 && doc.getTextWidth(amtText) > amtW - 5.6) {
    amtFont -= 0.3;
    doc.setFontSize(amtFont);
  }
  doc.text(amtText, amtX + 2.8, amtY + 10.4);

  // Cadre vert Reçu de paiement
  const cBoxY = 39;
  const cBoxH = 97;
  doc.setDrawColor(...GREEN);
  doc.setLineWidth(0.5);
  doc.roundedRect(cx, cBoxY, cw, cBoxH, 3.5, 3.5, 'S');

  // Étiquette « Reçu de paiement »
  const cTagW = 48;
  const cTagH = 7.6;
  doc.setFillColor(...GREEN);
  doc.roundedRect(cx + (cw - cTagW) / 2, cBoxY - cTagH / 2, cTagW, cTagH, cTagH / 2, cTagH / 2, 'F');
  doc.setFont('helvetica', 'bold');
  doc.setFontSize(10);
  doc.setTextColor(255, 255, 255);
  doc.text('Reçu de paiement', cx + cw / 2, cBoxY + 1.2, { align: 'center' });

  const cInnerX = cx + 4.5;
  const cInnerW = cw - 9;
  let cy = cBoxY + 13;
  cy = drawDottedRow(doc, cInnerX, cy, cInnerW, 'Nom', studentFullName, 8.6, 1) + 9;
  cy = drawDottedRow(doc, cInnerX, cy, cInnerW, 'Adresse', studentAddress, 8.6, 1) + 9;

  // Ligne Classe | Au titre de
  const splitW1 = cInnerW * 0.42;
  const splitW2 = cInnerW - splitW1 - 5;
  const cyA = drawDottedRow(doc, cInnerX, cy, splitW1, 'Classe', className, 8.6, 1);
  const cyB = drawDottedRow(doc, cInnerX + splitW1 + 5, cy, splitW2, 'Au titre de', feeTitle, 8.6, 1);
  cy = Math.max(cyA, cyB) + 9;

  cy = drawDottedRow(doc, cInnerX, cy, cInnerW, 'En lettres', amountWords, 8.6, 2) + 7;

  // Bandeau récapitulatif 3 colonnes : Total à payer | Déjà payé | Reste à payer
  const sumH = 13;
  doc.setFillColor(...GREEN_SOFT);
  doc.setDrawColor(...GREEN_BORDER);
  doc.setLineWidth(0.3);
  doc.roundedRect(cInnerX, cy, cInnerW, sumH, 2, 2, 'FD');

  const sumColW = cInnerW / 3;
  const sumItems: { label: string; value: string; color: [number, number, number] }[] = [
    { label: 'TOTAL À PAYER', value: totalDueFormatted, color: INK },
    { label: 'DÉJÀ PAYÉ', value: totalPaidFormatted, color: GREEN_DARK },
    { label: 'RESTE À PAYER', value: remainingFormatted, color: remainingValue > 0 ? RED_STAMP : GREEN_DARK },
  ];
  sumItems.forEach((item, i) => {
    const sx = cInnerX + i * sumColW;
    if (i > 0) {
      doc.setDrawColor(205, 232, 215);
      doc.setLineWidth(0.25);
      doc.line(sx, cy + 2.2, sx, cy + sumH - 2.2);
    }
    doc.setFont('helvetica', 'bold');
    doc.setFontSize(6);
    doc.setTextColor(...MUTED);
    doc.text(item.label, sx + 3, cy + 4.8);
    doc.setFontSize(8.5);
    doc.setTextColor(...item.color);
    const valStr = pdfText(item.value);
    let vf = 8.5;
    while (vf > 6 && doc.getTextWidth(valStr) > sumColW - 5.5) {
      vf -= 0.25;
      doc.setFontSize(vf);
    }
    doc.text(valStr, sx + 3, cy + 10.2);
  });

  // Cases à cocher + Signature autorisée en bas du cadre
  const cCbY = cBoxY + cBoxH - 6.2;
  let cbx = cInnerX;
  cbx += drawCheckbox(doc, cbx, cCbY, 2.7, isEspeces, 'ESPÈCES', 6.1) + 2.6;
  cbx += drawCheckbox(doc, cbx, cCbY, 2.7, isCheque, 'CHÈQUE', 6.1) + 2.6;
  cbx += drawCheckbox(doc, cbx, cCbY, 2.7, isMobile, 'MOBILE MONEY', 6.1) + 2.6;
  drawCheckbox(doc, cbx, cCbY, 2.7, isVirement, 'VIREMENT / CARTE', 6.1);

  const cSigW = 35;
  const cSigX = cInnerX + cInnerW - cSigW;
  const cSigY = cBoxY + cBoxH - 6.5;
  doc.setDrawColor(120, 120, 120);
  doc.setLineWidth(0.25);
  doc.line(cSigX, cSigY, cSigX + cSigW, cSigY);
  doc.setFont('helvetica', 'normal');
  doc.setFontSize(6.8);
  doc.setTextColor(...TEXT);
  doc.text('Signature autorisée', cSigX + cSigW / 2, cSigY + 3.2, { align: 'center' });

  // Tampon rouge « SOLDÉ » centré en bas du volet client si tout est payé
  if (isSettled) {
    drawRotatedStamp(doc, cx + cw / 2, cBoxY + cBoxH - 18, 28, 9.5, 10, 'SOLDÉ', RED_STAMP, RED_FILL);
  } else if (cancelled) {
    drawRotatedStamp(doc, cx + cw / 2, cBoxY + cBoxH - 18, 32, 9.5, 10, 'ANNULÉ', RED_STAMP, RED_FILL);
  }

  // Pied de page du volet client
  const footY = PAGE_H - 5.2;
  doc.setFont('helvetica', 'normal');
  doc.setFontSize(6.6);
  doc.setTextColor(...MUTED);
  doc.text(pdfText(`Adresse : ${schoolAddress}`).slice(0, 42), cx, footY);
  doc.text(schoolName.slice(0, 36), cx + cw / 2, footY, { align: 'center' });
  doc.text(pdfText(`Téléphone : ${schoolPhone}`).slice(0, 34), cx + cw, footY, { align: 'right' });

  return doc;
}

// ── Nom de fichier ────────────────────────────────────────────
// Windows interdit < > : " / \ | ? * et les caractères de contrôle ; "/" est en
// plus un séparateur de chemin, d'où le format jj_mm_aaaa.
const ILLEGAL_FILE_CHARS = /[<>:"/\\|?*\u0000-\u001f]/g;

function sanitizeFileName(value: string, maxLength = 60): string {
  return value
    .replace(ILLEGAL_FILE_CHARS, '')
    .replace(/\s+/g, ' ')
    .trim()
    // Un nom ne peut pas se terminer par un point ou une espace sous Windows.
    .replace(/[. ]+$/, '')
    .slice(0, maxLength)
    .trim();
}

export function buildReceiptFileName(opts: BuildReceiptOptions): string {
  const { student, payment } = opts;
  const name = sanitizeFileName(`${student.last_name} ${student.first_name}`.trim());
  const [y, m, d] = payment.payment_date.split('-');
  const date = y && m && d ? `${d}_${m}_${y}` : 'date_inconnue';
  const parts = [
    'RECU',
    sanitizeFileName(payment.receipt_number, 30),
    name || 'eleve',
    date,
  ].filter(Boolean);
  return `${parts.join('_')}.pdf`;
}

function escapeHtml(s: string): string {
  return (s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}

/**
 * Génère le reçu au format HTML A5 Paysage avec double volet :
 * - Volet gauche : Copie bureau (Office copy)
 * - Volet droite : Reçu de paiement (Client copy)
 * Avec ligne de découpe et ciseaux ✂, cases à cocher, montant en chiffres et en lettres.
 */
export function buildReceiptHtml(opts: BuildReceiptOptions): string {
  const { school, student, payment, totals, academicYearName } = opts;
  const currency = school.currency || 'XOF';
  const amountFormatted = formatMoney(payment.amount, currency);
  const amountWords = amountToFrenchWords(payment.amount, currency);
  const totalDueFormatted = formatMoney(totals?.total_due ?? 0, currency);
  const totalPaidFormatted = formatMoney(totals?.total_paid ?? 0, currency);
  const remainingValue = Math.max(0, totals?.remaining_balance ?? 0);
  const remainingFormatted = formatMoney(remainingValue, currency);
  const isSettled = (totals?.total_due ?? 0) > 0 && remainingValue <= 0 && payment.status !== 'CANCELLED';
  const dateFormatted = formatDate(payment.payment_date);

  const studentFullName = `${student.last_name || ''} ${student.first_name || ''}`.trim();
  const studentAddress = (student as any).address || school.address || school.city || school.country || '—';
  const className = student.class_name || 'Sans classe';

  let feeTitle = payment.fee_name || payment.fee_type_label || 'Frais de scolarité';
  if (payment.reference) {
    feeTitle += ` · Réf: ${payment.reference}`;
  }
  if (academicYearName && academicYearName !== '—') {
    feeTitle += ` (${academicYearName})`;
  }

  const receiptNumber = payment.receipt_number || 'N/A';

  const method = (payment.payment_method || '').toUpperCase();
  const isEspeces = method.includes('ESPECE');
  const isCheque = method.includes('CHEQUE');
  const isMobile = method.includes('MOBILE');
  const isVirement = method.includes('VIREMENT') || method.includes('CARTE') || (!isEspeces && !isCheque && !isMobile);

  const schoolName = escapeHtml(school.name || 'ÉTABLISSEMENT SCOLAIRE');
  const schoolAddress = escapeHtml(school.address || school.city || '');
  const schoolPhone = escapeHtml(school.phone || '');
  const schoolEmail = escapeHtml(school.email || '');

  return `<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Reçu ${escapeHtml(receiptNumber)} - ${escapeHtml(studentFullName)}</title>
<style>
  :root{
    --green:#2bb673;
    --green-light:#e6f8ee;
    --text:#333;
    --muted:#555;
    --line:#aaa;
  }
  *{box-sizing:border-box;margin:0;padding:0}
  html,body{
    width:100%;height:100%;margin:0;padding:0;
    font-family:'Segoe UI',Arial,sans-serif;color:var(--text);
    background:#dde3ea;
  }
  body{
    display:flex;align-items:center;justify-content:center;
    overflow:hidden;
  }
  .stage{
    display:flex;align-items:center;justify-content:center;
    width:100%;height:100%;padding:12px;
  }
  /* Dimensions exactes A5 Paysage : 210mm × 148mm */
  .receipt{
    position:relative;
    width:210mm;height:148mm;
    background:#fff;
    flex:none;
    display:grid;
    grid-template-columns:79mm 131mm;
    box-shadow:0 16px 36px -12px rgba(15,23,42,.28);
    transform-origin:center center;
    overflow:hidden;
  }
  .divider{
    position:absolute;left:79mm;top:0;bottom:0;
    border-left:1px dashed #999;pointer-events:none;z-index:2;
  }
  .scissors{
    position:absolute;left:calc(79mm - 2.2mm);bottom:2.2mm;
    font-size:11pt;line-height:1;background:#fff;color:#555;
    pointer-events:none;z-index:3;
  }

  .pill{
    background:var(--green);color:#fff;border-radius:999px;
    padding:1mm 2.6mm;font-size:6.8pt;font-weight:600;
    white-space:nowrap;flex-shrink:0;position:relative;z-index:1;
  }
  .field{
    background:var(--green-light);border-radius:999px;
    height:5.6mm;display:flex;align-items:center;
    padding:0 2.5mm 0 4.2mm;margin-left:-3mm;
    font-size:6.8pt;font-weight:700;color:#111;
    white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
    min-width:0;flex:1;
  }
  .receipt-title{font-weight:700;color:var(--green);letter-spacing:.2mm;line-height:1}

  /* ---------- Volet gauche : Copie bureau (79mm) ---------- */
  .office{
    width:79mm;height:148mm;
    padding:5.5mm 4.5mm 5mm 5.5mm;
    display:flex;flex-direction:column;gap:2.5mm;
  }
  .office-top{
    display:flex;align-items:flex-start;justify-content:space-between;gap:2mm;
  }
  .office .school-name{
    font-size:9.2pt;font-weight:700;color:#1e293b;line-height:1.18;
    word-break:break-word;
  }
  .office .receipt-title{font-size:13pt;flex-shrink:0}
  .office .info{
    font-size:6.6pt;line-height:1.35;color:var(--muted);
    word-break:break-word;
  }
  .office .meta{
    display:flex;flex-direction:column;gap:1.6mm;margin-top:0.5mm;
  }
  .office .meta-row{
    display:flex;align-items:center;width:100%;min-width:0;
  }
  .office .box{
    position:relative;flex:1;margin-top:3.5mm;
    border:0.5mm solid var(--green);border-radius:3.2mm;
    padding:7mm 3.5mm 3.5mm 3.5mm;
    display:flex;flex-direction:column;justify-content:space-between;
  }
  .office .box .tag{
    font-size:9pt;padding:0.9mm 4.8mm;top:-3.4mm;
  }
  .office .rows{
    display:flex;flex-direction:column;gap:4.2mm;
  }
  .office .row{font-size:7.6pt}
  .office .row-wrap .dots{
    white-space:normal;line-height:1.25;max-height:9mm;overflow:hidden;
  }
  .office-bottom{
    display:flex;flex-direction:column;gap:3.5mm;margin-top:3mm;
  }
  .office .checks{
    display:grid;grid-template-columns:1fr 1fr;gap:1.6mm 2mm;
  }
  .office .checks label{font-size:6.2pt;gap:1.3mm}
  .office .checks i{width:2.6mm;height:2.6mm}
  .office .sign-wrap{
    display:flex;justify-content:flex-end;margin-top:4mm;
  }
  .office .sign{width:34mm;font-size:6.6pt}

  /* ---------- Volet droit : Reçu client (131mm) ---------- */
  .client{
    width:131mm;height:148mm;
    padding:5.5mm 5.5mm 4.5mm 5.5mm;
    display:flex;flex-direction:column;gap:2.6mm;
  }
  .client-top{
    display:flex;align-items:center;justify-content:space-between;gap:2.5mm;
  }
  .client .receipt-title{font-size:15pt;flex-shrink:0}
  .client .meta-row{
    display:flex;align-items:center;min-width:0;
  }
  .client .meta-row.rn{flex:1.25;max-width:56mm}
  .client .meta-row.dt{flex:0.85;max-width:40mm}
  .client .brand-row{
    display:flex;align-items:center;justify-content:space-between;gap:4mm;
    margin-top:1mm;
  }
  .client .school-name{
    flex:1;min-width:0;text-align:center;
    font-size:12.5pt;font-weight:700;color:#1e293b;
    letter-spacing:.15mm;line-height:1.18;
  }
  .client .amount{
    flex-shrink:0;width:45mm;min-height:13mm;
    border:0.5mm solid var(--green);border-radius:2.2mm;
    padding:1.4mm 2.6mm;display:flex;flex-direction:column;justify-content:center;
    background:#fff;
  }
  .client .amount .lbl{
    font-size:6.4pt;color:var(--green);font-weight:600;line-height:1.2;
  }
  .client .amount .val{
    font-size:10.5pt;font-weight:700;color:#111;line-height:1.25;
    white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
  }
  .client .box{
    position:relative;flex:1;margin-top:3.8mm;
    border:0.5mm solid var(--green);border-radius:3.5mm;
    padding:8mm 4.5mm 4mm 4.5mm;
    display:flex;flex-direction:column;justify-content:space-between;
  }
  .client .box .tag{
    font-size:10pt;padding:1.1mm 7.5mm;top:-3.8mm;
  }
  .client .rows{
    display:flex;flex-direction:column;gap:4.2mm;
  }
  .client .row{font-size:8.6pt}
  .client .row-wrap .dots{
    white-space:normal;line-height:1.3;max-height:10mm;overflow:hidden;
  }
  .client .row-split{
    display:flex;align-items:flex-end;gap:4mm;
  }
  .client .row-split .half{
    display:flex;align-items:flex-end;flex:1;min-width:0;
  }
  .client .summary{
    display:grid;grid-template-columns:repeat(3,1fr);gap:2.5mm;
    margin-top:3.5mm;padding:2.2mm 3mm;
    border-radius:2.2mm;background:#f4fbf7;border:0.3mm solid #b7e4c7;
  }
  .client .summary-item{
    display:flex;flex-direction:column;gap:0.6mm;min-width:0;
  }
  .client .summary-item:not(:first-child){
    border-left:0.25mm solid #cde8d7;padding-left:2.8mm;
  }
  .client .summary-lbl{
    font-size:6.2pt;font-weight:600;color:var(--muted);text-transform:uppercase;letter-spacing:.1mm;
    white-space:nowrap;
  }
  .client .summary-val{
    font-size:8.4pt;font-weight:700;color:#1e293b;white-space:nowrap;
    overflow:hidden;text-overflow:ellipsis;
  }
  .client .summary-val.paid{color:#15803d}
  .client .summary-val.due{color:#b91c1c}
  .client .summary-val.settled{color:#15803d}
  .client-bottom{
    display:flex;align-items:flex-end;justify-content:space-between;gap:4mm;
    margin-top:3mm;
  }
  .client .checks{
    display:flex;flex-wrap:wrap;gap:2mm 3mm;align-items:center;
  }
  .client .checks label{font-size:6.6pt;gap:1.3mm}
  .client .checks i{width:2.8mm;height:2.8mm}
  .client .sign{width:38mm;font-size:7.2pt;flex-shrink:0}
  .stamp-sold{
    position:absolute;left:50%;bottom:13mm;z-index:2;
    padding:1.1mm 4.5mm;
    border:0.65mm solid #b91c1c;border-radius:1.6mm;
    outline:0.25mm solid #b91c1c;outline-offset:-1.1mm;
    color:#b91c1c;background:rgba(254,226,226,0.45);
    font-size:10.5pt;font-weight:800;letter-spacing:0.6mm;line-height:1.1;
    text-transform:uppercase;
    transform:translateX(-50%) rotate(-10deg);
    opacity:0.88;
    pointer-events:none;
    -webkit-print-color-adjust:exact;
    print-color-adjust:exact;
  }
  .client .footer{
    display:flex;align-items:center;justify-content:space-between;gap:3mm;
    font-size:6.8pt;color:var(--muted);padding:0 1mm;
  }
  .client .footer span{
    white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
  }

  /* ---------- Éléments communs ---------- */
  .box .tag{
    position:absolute;left:50%;transform:translateX(-50%);
    background:var(--green);color:#fff;border-radius:999px;
    text-align:center;font-weight:600;white-space:nowrap;
  }
  .row{display:flex;align-items:flex-end;color:#444;min-width:0}
  .row .lbl{font-weight:500;color:#333;white-space:nowrap;margin-right:1.5mm;flex-shrink:0}
  .row .dots{
    flex:1;border-bottom:0.25mm dotted var(--line);
    min-height:4mm;min-width:6mm;padding:0 1.4mm 0.4mm 1.4mm;
    font-weight:600;color:#111;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
  }
  .checks label{display:flex;align-items:center;color:#333;white-space:nowrap}
  .checks i{
    display:inline-flex;align-items:center;justify-content:center;
    border:0.25mm solid #666;border-radius:0.4mm;cursor:pointer;flex-shrink:0;
  }
  .checks i.on::after{
    content:"✓";font-size:7pt;line-height:1;color:var(--green);font-style:normal;font-weight:700;
  }
  .sign{
    text-align:center;border-top:0.25mm solid #777;
    padding-top:0.9mm;color:#333;white-space:nowrap;
  }

  [contenteditable]:hover{outline:1px dashed rgba(43,182,115,.7);outline-offset:1px;cursor:text}
  [contenteditable]:focus{outline:1.5px solid var(--green);outline-offset:1px}

  @page{size:A5 landscape;margin:0}
  @media print{
    html,body{
      width:210mm;height:148mm;background:#fff !important;
      display:block;overflow:visible;
    }
    .stage{display:block;width:210mm;height:148mm;padding:0;margin:0}
    .receipt{
      width:210mm;height:148mm;
      box-shadow:none !important;
      transform:none !important;
      margin:0 !important;
      page-break-inside:avoid;
      break-inside:avoid;
      -webkit-print-color-adjust:exact;
      print-color-adjust:exact;
    }
    [contenteditable]:hover,[contenteditable]:focus{outline:none}
  }
</style>
</head>
<body>
<div class="stage">
  <div class="receipt" id="receipt">
    <div class="divider"></div>
    <div class="scissors">✂</div>

    <!-- ================= OFFICE COPY ================= -->
    <div class="office">
      <div class="office-top">
        <div class="school-name" contenteditable="true">${schoolName}</div>
        <div class="receipt-title" contenteditable="true">REÇU</div>
      </div>
      <div class="info" contenteditable="true">Adresse : ${schoolAddress || '—'}<br>E-mail : ${schoolEmail || '—'}<br>Téléphone : ${schoolPhone || '—'}</div>
      <div class="meta">
        <div class="meta-row"><span class="pill" contenteditable="true">N° de reçu</span><div class="field" contenteditable="true">${escapeHtml(receiptNumber)}</div></div>
        <div class="meta-row"><span class="pill" contenteditable="true">Date</span><div class="field" contenteditable="true">${escapeHtml(dateFormatted)}</div></div>
      </div>

      <div class="box">
        <span class="tag" contenteditable="true">Copie bureau</span>
        <div class="rows">
          <div class="row"><span class="lbl" contenteditable="true">Nom</span><span class="dots" contenteditable="true">${escapeHtml(studentFullName)}</span></div>
          <div class="row"><span class="lbl" contenteditable="true">Adresse</span><span class="dots" contenteditable="true">${escapeHtml(studentAddress)}</span></div>
          <div class="row"><span class="lbl" contenteditable="true">Montant</span><span class="dots" contenteditable="true">${escapeHtml(amountFormatted)}</span></div>
          <div class="row row-wrap"><span class="lbl" contenteditable="true">En lettres</span><span class="dots" contenteditable="true">${escapeHtml(amountWords)}</span></div>
          <div class="row row-wrap"><span class="lbl" contenteditable="true">Au titre de</span><span class="dots" contenteditable="true">${escapeHtml(feeTitle)}</span></div>
        </div>
        <div class="office-bottom">
          <div class="checks">
            <label><i class="${isEspeces ? 'on' : ''}"></i><span contenteditable="true">ESPÈCES</span></label>
            <label><i class="${isCheque ? 'on' : ''}"></i><span contenteditable="true">CHÈQUE</span></label>
            <label><i class="${isMobile ? 'on' : ''}"></i><span contenteditable="true">MOBILE MONEY</span></label>
            <label><i class="${isVirement ? 'on' : ''}"></i><span contenteditable="true">VIREMENT / CARTE</span></label>
          </div>
          <div class="sign-wrap">
            <div class="sign" contenteditable="true">Signature autorisée</div>
          </div>
        </div>
      </div>
    </div>

    <!-- ================= CLIENT COPY ================= -->
    <div class="client">
      <div class="client-top">
        <div class="receipt-title" contenteditable="true">REÇU</div>
        <div class="meta-row rn"><span class="pill" contenteditable="true">N° de reçu</span><div class="field" contenteditable="true">${escapeHtml(receiptNumber)}</div></div>
        <div class="meta-row dt"><span class="pill" contenteditable="true">Date</span><div class="field" contenteditable="true">${escapeHtml(dateFormatted)}</div></div>
      </div>

      <div class="brand-row">
        <div class="school-name" contenteditable="true">${schoolName}</div>
        <div class="amount">
          <span class="lbl" contenteditable="true">Montant en chiffres</span>
          <div class="val" contenteditable="true">${escapeHtml(amountFormatted)}</div>
        </div>
      </div>

      <div class="box">
        <span class="tag" contenteditable="true">Reçu de paiement</span>
        <div class="rows">
          <div class="row"><span class="lbl" contenteditable="true">Nom</span><span class="dots" contenteditable="true">${escapeHtml(studentFullName)}</span></div>
          <div class="row"><span class="lbl" contenteditable="true">Adresse</span><span class="dots" contenteditable="true">${escapeHtml(studentAddress)}</span></div>
          <div class="row row-split">
            <div class="half" style="flex:0.9"><span class="lbl" contenteditable="true">Classe</span><span class="dots" contenteditable="true">${escapeHtml(className)}</span></div>
            <div class="half" style="flex:1.1"><span class="lbl" contenteditable="true">Au titre de</span><span class="dots" contenteditable="true">${escapeHtml(feeTitle)}</span></div>
          </div>
          <div class="row row-wrap"><span class="lbl" contenteditable="true">En lettres</span><span class="dots" contenteditable="true">${escapeHtml(amountWords)}</span></div>
          <div class="summary">
            <div class="summary-item">
              <span class="summary-lbl" contenteditable="true">Total à payer</span>
              <span class="summary-val" contenteditable="true">${escapeHtml(totalDueFormatted)}</span>
            </div>
            <div class="summary-item">
              <span class="summary-lbl" contenteditable="true">Déjà payé</span>
              <span class="summary-val paid" contenteditable="true">${escapeHtml(totalPaidFormatted)}</span>
            </div>
            <div class="summary-item">
              <span class="summary-lbl" contenteditable="true">Reste à payer</span>
              <span class="summary-val ${remainingValue > 0 ? 'due' : 'settled'}" contenteditable="true">${escapeHtml(remainingFormatted)}</span>
            </div>
          </div>
        </div>
        <div class="client-bottom">
          <div class="checks">
            <label><i class="${isEspeces ? 'on' : ''}"></i><span contenteditable="true">ESPÈCES</span></label>
            <label><i class="${isCheque ? 'on' : ''}"></i><span contenteditable="true">CHÈQUE</span></label>
            <label><i class="${isMobile ? 'on' : ''}"></i><span contenteditable="true">MOBILE MONEY</span></label>
            <label><i class="${isVirement ? 'on' : ''}"></i><span contenteditable="true">VIREMENT / CARTE</span></label>
          </div>
          <div class="sign" contenteditable="true">Signature autorisée</div>
        </div>
        ${isSettled ? '<div class="stamp-sold">SOLDÉ</div>' : ''}
      </div>

      <div class="footer">
        <span contenteditable="true">Adresse : ${schoolAddress || '—'}</span>
        <span contenteditable="true">${schoolName}</span>
        <span contenteditable="true">Téléphone : ${schoolPhone || '—'}</span>
      </div>
    </div>
  </div>
</div>

<script>
  document.querySelectorAll('.checks i').forEach(function(b){
    b.addEventListener('click',function(){b.classList.toggle('on')});
  });

  function fitReceipt(){
    var el = document.getElementById('receipt');
    if(!el) return;
    if(window.matchMedia && window.matchMedia('print').matches){
      el.style.transform = '';
      return;
    }
    var padX = 24, padY = 24;
    var availW = Math.max(100, window.innerWidth - padX);
    var availH = Math.max(100, window.innerHeight - padY);
    var scale = Math.min(availW / el.offsetWidth, availH / el.offsetHeight, 1.35);
    el.style.transform = 'scale(' + scale.toFixed(4) + ')';
  }
  window.addEventListener('resize', fitReceipt);
  window.addEventListener('beforeprint', function(){
    var el = document.getElementById('receipt');
    if(el) el.style.transform = 'none';
  });
  window.addEventListener('afterprint', fitReceipt);
  fitReceipt();
</script>
</body>
</html>`;
}

export function saveReceiptPdf(opts: BuildReceiptOptions): void {
  const doc = buildReceiptPdf(opts);
  doc.save(buildReceiptFileName(opts));
}

