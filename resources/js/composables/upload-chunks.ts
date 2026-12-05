import { ScreenHttpError } from '../runtime/http'
import { uploadEndpoint } from '../runtime/paths'

/**
 * Split a file selection into the batches ONE upload request may carry.
 *
 * PHP turns a request away when it holds more than `max_file_uploads` files
 * or more than `post_max_size` bytes — not with an error the page can show,
 * but with a warning in place of the response, so the upload fails without a
 * trace. The limits therefore have to be honoured before the request is sent.
 *
 * A single file larger than the byte limit gets a batch of its own: it cannot
 * be made to fit, and the server's size validation is what should reject it.
 */
export function chunkUploads<T extends { size: number }>(files: T[], maxFiles: number, maxBytes: number): T[][] {
    const limit = maxFiles > 0 ? maxFiles : files.length
    const chunks: T[][] = []

    let chunk: T[] = []
    let bytes = 0

    for (const file of files) {
        const full = chunk.length >= limit
        const tooLarge = maxBytes > 0 && chunk.length > 0 && bytes + file.size > maxBytes

        if (full || tooLarge) {
            chunks.push(chunk)
            chunk = []
            bytes = 0
        }

        chunk.push(file)
        bytes += file.size
    }

    if (chunk.length > 0) {
        chunks.push(chunk)
    }

    return chunks
}

export interface UploadQueueState {
    uploading: boolean
    uploadedCount: number
    totalCount: number
    error: string
}

export interface UploadQueueOptions<T extends { size: number }> {
    maxFiles: number
    maxBytes: number
    /** Resolves when the batch arrived, rejects with the message to show (or '') otherwise. */
    send: (batch: T[]) => Promise<void>
    onChange?: (state: UploadQueueState) => void
}

/**
 * The upload queue of one dropzone: every selection is split into batches
 * (chunkUploads) and sent one batch after the other through `send`.
 *
 * - A selection added while an upload runs is QUEUED and uploaded right after.
 * - A batch that fails ends the run: `uploading` resets, the rest of the queue
 *   is discarded and `error` carries the reason (empty for a cancellation).
 */
export function createUploadQueue<T extends { size: number }>({ maxFiles, maxBytes, send, onChange = () => {} }: UploadQueueOptions<T>) {
    const pending: T[] = []
    const state: UploadQueueState = { uploading: false, uploadedCount: 0, totalCount: 0, error: '' }
    let running: Promise<void> = Promise.resolve()

    const emit = (): void => onChange({ ...state })

    async function run(): Promise<void> {
        state.uploading = true
        emit()

        try {
            while (pending.length > 0) {
                const selection = pending.splice(0, pending.length)

                for (const batch of chunkUploads(selection, maxFiles, maxBytes)) {
                    await send(batch)
                    state.uploadedCount += batch.length
                    emit()
                }
            }
        } catch (reason) {
            pending.length = 0
            state.error = typeof reason === 'string' ? reason : ''
        } finally {
            state.uploading = false
            state.uploadedCount = 0
            state.totalCount = 0
            emit()
        }
    }

    return {
        /** Settles once everything queued so far is done. */
        add(files: Iterable<T> | ArrayLike<T> | null | undefined): Promise<void> {
            const selection = Array.from(files ?? [])

            if (selection.length === 0) {
                return running
            }

            if (!state.uploading) {
                state.error = ''
                state.uploadedCount = 0
                state.totalCount = 0
            }

            pending.push(...selection)
            state.totalCount += selection.length

            if (state.uploading) {
                emit()

                return running
            }

            running = run()

            return running
        },
        state: (): UploadQueueState => ({ ...state }),
    }
}

/**
 * Upload files to the screen upload endpoint (multipart `files[]`) and return
 * their references — write them into the screen property that receives the
 * files (`screen.set('temporaryFiles', refs, { live: true })`).
 */
export async function uploadFiles(files: File[]): Promise<string[]> {
    const body = new FormData()
    files.forEach((file) => body.append('files[]', file))

    const headers: Record<string, string> = {
        Accept: 'application/json',
        'X-Requested-With': 'XMLHttpRequest',
        'X-Noerd-Frame': '1',
    }
    const token = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/)
    if (token) {
        headers['X-XSRF-TOKEN'] = decodeURIComponent(token[1])
    }

    const response = await fetch(uploadEndpoint(), { method: 'POST', credentials: 'same-origin', headers, body })

    if (!response.ok) {
        throw new ScreenHttpError(response.status, await response.text().catch(() => null))
    }

    const result = (await response.json()) as { references?: string[] }

    return result.references ?? []
}
