// The JavaScript of the browser's own I/O (E8.4.2): a Blob download, the clipboard and a bounded read of a file and an external link. Everything else is Rust. The lines of
// code in this folder are counted by `scripts/glue-lines.mjs` and must stay under 40; a comment and a blank line are not code.
// The clipboard calls are made in the call that came from the person's input, and return the promise: nothing waits before them.
export function save(bytes, name, mime) {
    const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
    const link = Object.assign(document.createElement('a'), { href: url, download: name });
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
export function copyText(text) {
    return navigator.clipboard.writeText(text);
}
export function copyImage(bytes, mime) {
    return navigator.clipboard.write([new ClipboardItem({ [mime]: new Blob([bytes], { type: mime }) })]);
}
export function read(file, limit) {
    return file.slice(0, limit + 1).arrayBuffer();
}
export function open(url) {
    window.open(url, '_blank', 'noopener,noreferrer');
}
