import { describe, expect, it } from 'vitest'
import { chunkUploads, createUploadQueue } from '../../resources/js/composables/upload-chunks'

/**
 * The dropzone must never hand PHP a request it refuses — more files than
 * `max_file_uploads` or more bytes than `post_max_size` — because such a
 * request fails without an error the page can show.
 */
const files = (count: number, size = 1) => Array.from({ length: count }, (_, i) => ({ name: `file-${i}.txt`, size }))
const sizes = (chunks: unknown[][]) => chunks.map((chunk) => chunk.length)

describe('chunkUploads', () => {
    it('splits by the file limit and keeps the remainder', () => {
        expect(sizes(chunkUploads(files(40), 20, 0))).toEqual([20, 20])
        expect(sizes(chunkUploads(files(41), 20, 0))).toEqual([20, 20, 1])
        expect(sizes(chunkUploads(files(15), 20, 0))).toEqual([15])
        expect(chunkUploads([], 20, 0)).toEqual([])
    })

    it('splits by the byte limit and isolates an oversized file', () => {
        expect(sizes(chunkUploads(files(10, 30), 20, 100))).toEqual([3, 3, 3, 1])
        expect(sizes(chunkUploads([{ size: 500 }, { size: 1 }], 20, 100))).toEqual([1, 1])
    })

    it('produces no empty chunks for an unknown limit and keeps the order', () => {
        expect(sizes(chunkUploads(files(5), 0, 0))).toEqual([5])
        expect(chunkUploads(files(25), 20, 0).flat().map((file) => file.name)).toEqual(files(25).map((file) => file.name))
    })
})

describe('createUploadQueue', () => {
    it('queues a selection added during an upload', async () => {
        const sent: string[][] = []
        let release: () => void = () => {}
        const queue = createUploadQueue<{ name: string; size: number }>({
            maxFiles: 2,
            maxBytes: 0,
            send: (batch) => {
                sent.push(batch.map((file) => file.name))
                return sent.length === 1 ? new Promise<void>((resolve) => (release = resolve)) : Promise.resolve()
            },
        })

        const first = queue.add(files(2))
        expect(queue.state().uploading).toBe(true)

        const second = queue.add([{ name: 'late.txt', size: 1 }])
        expect(queue.state().totalCount).toBe(3)

        release()
        await Promise.all([first, second])

        expect(sent).toEqual([['file-0.txt', 'file-1.txt'], ['late.txt']])
        expect(queue.state().uploading).toBe(false)
    })

    it('unlocks after a failure and reports its message', async () => {
        const queue = createUploadQueue({ maxFiles: 1, maxBytes: 0, send: () => Promise.reject('Upload failed') })
        await queue.add(files(3))

        expect(queue.state().uploading).toBe(false)
        expect(queue.state().error).toBe('Upload failed')
    })

    it('stops silently after a cancellation', async () => {
        const sent: unknown[] = []
        const queue = createUploadQueue({
            maxFiles: 1,
            maxBytes: 0,
            send: (batch) => {
                sent.push(batch)
                return Promise.reject('')
            },
        })
        await queue.add(files(3))

        expect(queue.state().uploading).toBe(false)
        expect(queue.state().error).toBe('')
        expect(sent).toHaveLength(1)
    })
})
