import { afterEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import Dropzone from '../../resources/js/views/dropzone.vue'
import ImageField from '../../resources/js/fields/themes/default/image.vue'
import FileField from '../../resources/js/fields/themes/default/file.vue'
import { uploadInChunks } from '../../resources/js/components/detail/fields/upload'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * Uploads: the dropzone markup (DropzoneTest), the image field's preview
 * actions (ImageFieldTest) and the file/image fields' batched uploads with a
 * visible error.
 */
afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
})

function respond(...answers: Array<{ status: number; body: unknown }>) {
    const fetch = vi.fn()
    answers.forEach(({ status, body }) => fetch.mockResolvedValueOnce(new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })))
    vi.stubGlobal('fetch', fetch)

    return fetch
}

const file = (name: string, size = 10) => new File(['x'.repeat(size)], name)

describe('dropzone', () => {
    it('binds accept, prints the limits and renders a keyed row with an accessible remove button', () => {
        const wrapper = mountInScreen(Dropzone, {}, makeScreen({ files: [] }, { accept: '.pdf,.jpg', maxSize: '2 MB', unlimited: false, uploadChunk: { files: 20, bytes: 0 }, fileRows: [{ name: 'invoice.pdf', size: '2 KB' }] }))

        expect(wrapper.find('input[type="file"]').attributes('accept')).toBe('.pdf,.jpg')
        expect(wrapper.text()).toContain('2 MB')
        expect(wrapper.text()).toContain('invoice.pdf')
        expect(wrapper.text()).toContain('2 KB')
        expect(wrapper.find('[aria-label="Remove file"]').exists()).toBe(true)
    })
})

describe('image field', () => {
    const field = (resolved: Record<string, unknown>) => ({ field: { name: 'detailData.image', label: 'Image', type: 'image', resolved } })

    it('offers choose-from-media without a preview', () => {
        const wrapper = mountInScreen(ImageField, field({ previewUrl: null, mediaAvailable: true }), makeScreen({ detailData: {} }))

        expect(wrapper.find('button').text()).toBe('Choose image from media')
    })

    it('shows hover actions over a preview and asks before removing', async () => {
        const screen = makeScreen({ detailData: { image: 5 } })
        const call = vi.spyOn(screen, 'call').mockResolvedValue(undefined as never)
        const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false)
        const wrapper = mountInScreen(ImageField, field({ previewUrl: 'https://example.com/photo.jpg', mediaAvailable: true }), screen)

        expect(wrapper.find('.group-hover\\:opacity-100').exists()).toBe(true)
        await wrapper.find('[aria-label="Remove this image"]').trigger('click')

        expect(confirm).toHaveBeenCalledWith('Remove this image? The original file stays in the media library.')
        expect(call).not.toHaveBeenCalled()
    })

    it('shows the server validation of the upload', () => {
        const screen = makeScreen({ detailData: {} })
        screen.errors.value = { 'imageUploads.image': ['The image uploads.image field must be an image.'] }
        const wrapper = mountInScreen(ImageField, field({ previewUrl: null, mediaAvailable: false }), screen)

        expect(wrapper.text()).toContain('must be an image')
    })
})

describe('batched uploads', () => {
    it('uploads a selection in the batches one request may carry and keeps the order', async () => {
        const fetch = respond({ status: 200, body: { references: ['r1', 'r2'] } }, { status: 200, body: { references: ['r3'] } })

        const references = await uploadInChunks([file('a'), file('b'), file('c')], { files: 2, bytes: 0 })

        expect(fetch).toHaveBeenCalledTimes(2)
        expect(references).toEqual(['r1', 'r2', 'r3'])
    })

    it('rejects with the first validation message of a refused batch', async () => {
        respond({ status: 422, body: { errors: { 'files.0': ['The file is too large.'] } } })

        await expect(uploadInChunks([file('a')], null)).rejects.toThrow('The file is too large.')
    })

    it('shows a failed upload next to the file field', async () => {
        respond({ status: 500, body: {} })
        const wrapper = mountInScreen(FileField, { field: { name: 'model.attachment', label: 'Attachment', type: 'file', resolved: { uploadChunk: { files: 20, bytes: 0 } } } }, makeScreen({ model: {} }))
        const input = wrapper.find('input[type="file"]')
        Object.defineProperty(input.element, 'files', { value: [file('a')], configurable: true })

        await input.trigger('change')
        await flushPromises()

        expect(wrapper.text()).toContain('The upload failed.')
    })
})
