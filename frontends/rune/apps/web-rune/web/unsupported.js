// The one script of the two refusal pages (E8.4.3): keep the query of the page (a file name, a live flag) when the build is
// opened anyway, with `unsupported=ignore` added. The link works without this script, with only the override in it.
const link = document.getElementById('anyway');
const query = new URLSearchParams(location.search);
query.set('unsupported', 'ignore');
link.href = `./?${query}`;
