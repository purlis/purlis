// PROTOTYPE for #10723. The theme's own fonts, as the stories are handed them.
import { fetchFacesWith } from "../../src/theme/theme";

export function drawFaces() {
  fetchFacesWith(async (asset: string) => {
    const { default: all } = await import("virtual:purlis-faces" as string);
    const text: string | undefined = all[asset];
    if (text === undefined) return undefined;
    return Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
  });
}
