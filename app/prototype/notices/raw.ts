// PROTOTYPE (#10909), throwaway. What a chat wrote is drawn as it is.
/** What cannot be seen, or looks like another letter, is named where it stands. */
const ODD = /[\u0000-\u0008\u000B-\u001F\u007F-\u00A0\u00AD\u0370-\u03FF\u0400-\u04FF\u2000-\u200F\u2028-\u202F\u205F-\u206F\uFEFF\uFF01-\uFF5E]/g;
export const raw = (text: string) => text.replace(ODD, (one) => `${/\p{L}/u.test(one) ? one : ""}‹U+${one.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}›`).replaceAll("\t", "⇥").replaceAll("`", "\uE000");
