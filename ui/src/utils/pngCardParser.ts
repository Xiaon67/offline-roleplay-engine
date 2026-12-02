/**
 * Client-side TavernCard V2 PNG metadata extractor (`ccv3` / `chara` tEXt chunks)
 * for drag-and-drop / <input type="file"> PNG uploads in browser/WebView.
 */
export async function extractCardJsonFromPngFile(file: File): Promise<string> {
  const buf = await file.arrayBuffer();
  const bytes = new Uint8Array(buf);

  const PNG_SIG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  if (bytes.length < 8 || !PNG_SIG.every((b, i) => bytes[i] === b)) {
    throw new Error('Selected file is not a valid PNG image.');
  }

  const view = new DataView(buf);
  const decoder = new TextDecoder('utf-8');
  const latin1 = new TextDecoder('latin1');
  let offset = 8;
  let ccv3Text: string | null = null;
  let charaText: string | null = null;

  while (offset + 12 <= bytes.length) {
    const length = view.getUint32(offset, false);
    const type = latin1.decode(bytes.subarray(offset + 4, offset + 8));
    const dataStart = offset + 8;
    const dataEnd = dataStart + length;
    if (dataEnd + 4 > bytes.length) break;

    if (type === 'tEXt') {
      const chunkData = bytes.subarray(dataStart, dataEnd);
      const nulIdx = chunkData.indexOf(0);
      if (nulIdx !== -1) {
        const keyword = latin1.decode(chunkData.subarray(0, nulIdx)).toLowerCase();
        const text = latin1.decode(chunkData.subarray(nulIdx + 1));
        if (keyword === 'ccv3') ccv3Text = text;
        else if (keyword === 'chara') charaText = text;
      }
    } else if (type === 'iTXt') {
      const chunkData = bytes.subarray(dataStart, dataEnd);
      const nulIdx = chunkData.indexOf(0);
      if (nulIdx !== -1) {
        const keyword = latin1.decode(chunkData.subarray(0, nulIdx)).toLowerCase();
        const compressionFlag = chunkData[nulIdx + 1];
        if (compressionFlag === 0) {
          // Skip compressionFlag(1), compressionMethod(1), languageTag\0, translatedKeyword\0
          let cursor = nulIdx + 3;
          const langEnd = chunkData.indexOf(0, cursor);
          if (langEnd !== -1) {
            cursor = langEnd + 1;
            const transEnd = chunkData.indexOf(0, cursor);
            if (transEnd !== -1) {
              cursor = transEnd + 1;
              const text = decoder.decode(chunkData.subarray(cursor));
              if (keyword === 'ccv3') ccv3Text = text;
              else if (keyword === 'chara') charaText = text;
            }
          }
        }
      }
    } else if (type === 'IEND') {
      break;
    }

    offset = dataEnd + 4;
  }

  const rawPayload = ccv3Text || charaText;
  if (!rawPayload) {
    throw new Error('PNG does not contain embedded TavernCard V2 (ccv3/chara) metadata.');
  }

  // Decode base64 (or handle raw JSON if already unencoded)
  const trimmed = rawPayload.trim();
  let jsonStr = trimmed;
  if (!trimmed.startsWith('{')) {
    const cleanB64 = trimmed.replace(/\s+/g, '');
    const bin = atob(cleanB64);
    const decodedBytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) decodedBytes[i] = bin.charCodeAt(i);
    jsonStr = decoder.decode(decodedBytes);
  }

  // Embed PNG as avatar data URL if the card JSON lacks one
  try {
    const parsed = JSON.parse(jsonStr);
    const dataObj = parsed?.data && typeof parsed.data === 'object' ? parsed.data : parsed;
    if (dataObj && !dataObj.avatar && !dataObj.avatar_url) {
      const dataUrl = await fileToDataUrl(file);
      dataObj.avatar = dataUrl;
    }
    return JSON.stringify(parsed);
  } catch {
    return jsonStr;
  }
}

function fileToDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}
