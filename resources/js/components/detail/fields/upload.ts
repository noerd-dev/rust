import { ScreenHttpError } from '../../../runtime/http'
import { __ } from '../../../runtime/i18n'
import { uploadEndpoint } from '../../../runtime/paths'
import { chunkUploads } from '../../../composables/upload-chunks'

function xsrfToken(): string | null {
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/)

    return match ? decodeURIComponent(match[1]) : null
}

/**
 * Upload files of a file input (WithFileUploads): POST multipart `files[]`
 * and answer the references (`noerd-upload:…`) the screen property takes.
 */
export async function uploadFiles(files: File[] | FileList): Promise<string[]> {
    const body = new FormData()
    Array.from(files).forEach((file) => body.append('files[]', file))

    const headers: Record<string, string> = { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest', 'X-Noerd-Frame': '1' }
    const token = xsrfToken()
    if (token) {
        headers['X-XSRF-TOKEN'] = token
    }

    const response = await fetch(uploadEndpoint(), { method: 'POST', credentials: 'same-origin', headers, body })

    if (!response.ok) {
        throw new ScreenHttpError(response.status, await response.json().catch(() => null))
    }

    const result = (await response.json()) as { references?: string[] }

    return result.references ?? []
}

/** What one upload request may carry (DetailPresenter: `field.resolved.uploadChunk`). */
export interface UploadChunk {
    files: number
    bytes: number
}

/**
 * Upload a selection in the batches one request may carry (PHP drops a request
 * over max_file_uploads / post_max_size without an error the page could show)
 * and answer all references in order. A failed batch rejects with the message
 * to show next to the field.
 */
export async function uploadInChunks(files: File[] | FileList, limits: UploadChunk | null | undefined): Promise<string[]> {
    const references: string[] = []

    try {
        for (const batch of chunkUploads(Array.from(files), limits?.files ?? 0, limits?.bytes ?? 0)) {
            references.push(...(await uploadFiles(batch)))
        }
    } catch (error) {
        const validation = error instanceof ScreenHttpError ? firstMessage(error.body) : null

        throw new Error(validation ?? __('The upload failed. Please try again, or select fewer or smaller files.'))
    }

    return references
}

/** The first validation message of a 422 answer (`{errors: {files.0: ['…']}}`), if any. */
function firstMessage(body: unknown): string | null {
    const errors = (body as { errors?: Record<string, string[]> } | null)?.errors

    if (!errors) {
        return null
    }

    for (const messages of Object.values(errors)) {
        if (Array.isArray(messages) && typeof messages[0] === 'string') {
            return messages[0]
        }
    }

    return null
}
