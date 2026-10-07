/** Entry of `dist/host/iconv.cjs`: `iconv-lite` on its own, required lazily by `text-codec.ts`. */
import iconv from "iconv-lite";

export const decode = iconv.decode.bind(iconv);
export const encode = iconv.encode.bind(iconv);
