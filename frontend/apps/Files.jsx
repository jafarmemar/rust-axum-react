import { useEffect, useRef, useState } from 'react'

export default function Files() {
  const token = useRef()
  const request = useRef(null)
  const [files, setFiles] = useState([])
  const [status, setStatus] = useState('')
  const [progress, setProgress] = useState(null)
  useEffect(() => () => {
    const current = request.current
    request.current = null
    current?.abort()
  }, [])

  function finish(current, message) {
    if (request.current !== current) return
    request.current = null
    setStatus(message)
    setProgress(null)
  }

  function upload(event) {
    event.preventDefault()
    if (request.current) return
    const selected = event.currentTarget.elements.files.files
    const xhr = new XMLHttpRequest()
    request.current = xhr
    xhr.open('POST', '/api/files')
    xhr.setRequestHeader('Authorization', 'Bearer ' + token.current.value)
    xhr.responseType = 'json'
    setProgress(0)
    setStatus('Uploading…')
    xhr.upload.onprogress = e => {
      if (e.lengthComputable && request.current === xhr) setProgress(Math.round(e.loaded * 100 / e.total))
    }
    xhr.onload = () => {
      if (xhr.status === 201 && Array.isArray(xhr.response) && request.current === xhr) {
        setFiles(xhr.response)
        finish(xhr, 'Upload complete')
      } else finish(xhr, `Upload failed (${xhr.status}). Check the server and token.`)
    }
    xhr.onerror = () => finish(xhr, 'Network error')
    xhr.onabort = () => finish(xhr, 'Upload cancelled')
    if (selected.length === 1) {
      xhr.setRequestHeader('X-File-Name', encodeURIComponent(selected[0].name))
      xhr.setRequestHeader('Content-Type', 'application/octet-stream')
      xhr.send(selected[0])
    } else {
      const form = new FormData()
      for (const file of selected) form.append('files', file)
      xhr.send(form)
    }
  }

  async function save(file) {
    if (request.current) return
    const controller = new AbortController()
    request.current = controller
    setProgress(0)
    setStatus('Downloading…')
    try {
      const handle = await window.showSaveFilePicker({ suggestedName: file.id })
      const response = await fetch('/api/files/' + file.id, {
        headers: { Authorization: 'Bearer ' + token.current.value }, signal: controller.signal,
      })
      if (!response.ok) throw Error()
      let bytes = 0
      const meter = new TransformStream({
        transform(chunk, stream) {
          bytes += chunk.byteLength
          if (file.size) setProgress(Math.round(bytes * 100 / file.size))
          stream.enqueue(chunk)
        },
      })
      await response.body.pipeThrough(meter).pipeTo(await handle.createWritable(), { signal: controller.signal })
      finish(controller, 'Download complete')
    } catch (error) {
      controller.abort()
      finish(controller, error.name === 'AbortError' ? 'Download cancelled' : 'Download failed')
    }
  }

  return <section>
    <h2>File transfers</h2>
    <p>Requires a configured file store. Select one file for a raw upload or several for multipart.</p>
    <form className="grid gap-4" onSubmit={upload}>
      <label className="grid gap-2 font-bold">Transfer token
        <input ref={token} type="password" autoComplete="off" pattern="[!-~]{32,}" title="At least 32 non-space ASCII characters"
          className="rounded border border-line p-3" required />
      </label>
      <input type="file" name="files" multiple required aria-label="Files to upload"
        className="w-full text-sm file:me-3 file:cursor-pointer file:rounded-lg file:bg-mint file:p-3 file:font-bold" />
      {progress == null ? <button className="button justify-self-start">Upload</button> : <>
        <progress className="w-full accent-accent" value={progress} max="100" />
        <button type="button" className="button secondary justify-self-start" onClick={() => request.current?.abort()}>Cancel</button>
      </>}
    </form>
    <p role="status">{status}</p>
    {files.map(file => <div key={file.id} className="flex flex-wrap items-center justify-between gap-2">
      <code className="break-all">/api/files/{file.id}</code>
      {window.showSaveFilePicker ? <button className="text-link" disabled={progress != null}
        onClick={() => save(file)}>Save to disk</button> : <span>Use an authenticated download client.</span>}
    </div>)}
  </section>
}
