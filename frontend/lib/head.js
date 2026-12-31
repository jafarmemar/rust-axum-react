// Only replace tags owned by this renderer. Leave charset, viewport and HTMX policy alone.
export function applyHead({ title, canonical, names, properties, lang, dir }) {
  document.title = title
  for (const [key, value] of Object.entries({ lang, dir })) {
    if (value) document.documentElement.setAttribute(key, value)
    else document.documentElement.removeAttribute(key)
  }
  document.querySelector('link[rel="canonical"]').href = canonical
  for (const tag of document.head.querySelectorAll('meta[data-managed]')) tag.remove()
  for (const [attribute, entries] of [['name', names], ['property', properties]]) {
    for (const [key, content] of Object.entries(entries)) {
      const tag = document.createElement('meta')
      tag.setAttribute(attribute, key)
      tag.content = content
      tag.dataset.managed = ''
      document.head.append(tag)
    }
  }
}
