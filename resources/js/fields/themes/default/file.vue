<script setup lang="ts">
import { ref } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import { uploadInChunks } from '../../../components/detail/fields/upload'
import type { FieldConfig } from '../../../components/detail/types'

/**
 * themes/default/file: the chosen files are uploaded first; the screen
 * property receives the upload references (one, or a list with `multiple`).
 */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, label, readonly, live, errors, screen } = useField(props)
const uploading = ref(false)
const uploadError = ref('')

async function onChange(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement
    if (!input.files || input.files.length === 0) {
        return
    }
    uploading.value = true
    uploadError.value = ''
    try {
        const references = await uploadInChunks(input.files, props.field.resolved?.uploadChunk as { files: number; bytes: number } | undefined)
        await screen.set(name.value, props.field.multiple ? references : (references[0] ?? null), { live: live.value })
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
        <InputLabel v-if="label" :for="name" :value="__(label)" />
        <input
            type="file"
            :id="name"
            :multiple="Boolean(field.multiple)"
            :accept="field.accept || undefined"
            :disabled="readonly || uploading"
            class="focus:ring-brand-border block h-10 w-full rounded-lg border border-zinc-200 bg-white py-2 ps-3 pe-3 text-base text-zinc-700 file:mr-4 file:rounded file:border-0 file:bg-zinc-100 file:px-4 file:py-1 file:text-sm file:font-medium file:text-zinc-700 focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
            @change="onChange"
        />
        <InputError :messages="uploadError ? [uploadError] : errors" class="mt-2" />
    </div>
</template>
