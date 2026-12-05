<script setup lang="ts">
import { computed, ref } from 'vue'
import { PhotoIcon } from '@heroicons/vue/24/outline'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import Button from '../../../components/ui/Button.vue'
import { uploadInChunks } from '../../../components/detail/fields/upload'
import type { FieldConfig } from '../../../components/detail/types'

/**
 * themes/default/image: preview (resolved on the server through the media
 * resolver) plus "choose from media" / remove; without the media module a
 * plain upload into `imageUploads.{key}`.
 */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, label, readonly, errors, resolved, screen } = useField(props)
const uploading = ref(false)
const uploadError = ref('')

const key = computed(() => name.value.replace('detailData.', ''))
// The server validates the upload into `imageUploads.{key}` (an image, the size): show its message too.
const uploadErrors = computed(() => [...errors.value, ...(screen.errors.value[`imageUploads.${key.value}`] ?? [])])
const previewUrl = computed(() => resolved.value.previewUrl ?? null)
const mediaAvailable = computed(() => Boolean(resolved.value.mediaAvailable))
// Characters that would break out of the CSS url('…') context are stripped.
const safePreviewUrl = computed(() => (previewUrl.value !== null ? String(previewUrl.value).replace(/['"()\\\s]/g, '') : null))

function chooseFromMedia(): void {
    void screen.call('openSelectMediaModal', key.value)
}

function deleteImage(): void {
    if (window.confirm(__('Remove this image? The original file stays in the media library.'))) {
        void screen.call('deleteImage', key.value)
    }
}

async function onUpload(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement
    if (!input.files || input.files.length === 0) {
        return
    }
    uploading.value = true
    uploadError.value = ''
    try {
        const [reference] = await uploadInChunks([input.files[0]], resolved.value.uploadChunk as { files: number; bytes: number } | undefined)
        await screen.set(`imageUploads.${key.value}`, reference ?? null, { live: true })
    } catch (error) {
        uploadError.value = error instanceof Error ? error.message : String(error)
        input.value = ''
    } finally {
        uploading.value = false
    }
}
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" />

        <div v-if="previewUrl" class="group relative mt-1 h-[150px] w-[150px] overflow-hidden rounded-lg border border-zinc-200 bg-zinc-50">
            <div class="absolute inset-0" :style="{ background: `url('${safePreviewUrl}') center / cover` }"></div>

            <div v-if="!readonly" class="absolute top-2 right-2 flex gap-1 opacity-0 transition-opacity group-hover:opacity-100">
                <button
                    v-if="mediaAvailable"
                    type="button"
                    :title="__('Choose image from media')"
                    :aria-label="__('Choose image from media')"
                    class="flex h-7 w-7 items-center justify-center rounded-full bg-white/90 shadow transition-colors hover:bg-white"
                    @click="chooseFromMedia"
                >
                    <PhotoIcon class="h-4 w-4 text-zinc-600" />
                </button>
                <button
                    type="button"
                    :title="__('Remove this image')"
                    :aria-label="__('Remove this image')"
                    class="flex h-7 w-7 items-center justify-center rounded-full bg-white/90 shadow transition-colors hover:bg-white"
                    @click="deleteImage"
                >
                    <span class="text-lg leading-none text-red-600">×</span>
                </button>
            </div>
        </div>

        <div v-if="(!previewUrl || !mediaAvailable) && !readonly" class="mt-2 flex gap-2">
            <Button v-if="mediaAvailable" variant="secondary" type="button" @click="chooseFromMedia">
                {{ __('Choose image from media') }}
            </Button>
            <input
                v-else
                type="file"
                accept="image/*"
                :disabled="uploading"
                class="focus:ring-brand-border block h-10 w-full rounded-lg border border-zinc-200 bg-white py-2 ps-3 pe-3 text-base text-zinc-700 file:mr-4 file:rounded file:border-0 file:bg-zinc-100 file:px-4 file:py-1 file:text-sm file:font-medium file:text-zinc-700 focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
                @change="onUpload"
            />
        </div>

        <InputError :messages="uploadError ? [uploadError] : uploadErrors" class="mt-2" />
    </div>
</template>
