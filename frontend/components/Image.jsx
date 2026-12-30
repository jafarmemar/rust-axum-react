export function Image({ priority = false, loading = priority ? 'eager' : 'lazy', alt, ...props }) {
  return <img alt={alt} loading={loading} decoding="async" fetchPriority={priority ? 'high' : 'auto'} {...props} />
}
