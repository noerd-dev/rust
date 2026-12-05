<script setup lang="ts">
import { computed, ref } from 'vue'
import { useScreen } from '../composables/useScreen'
import { createUploadQueue, uploadFiles } from '../composables/upload-chunks'
import { __ } from '../runtime/i18n'

/**
 * noerd::dropzone: the files go to POST /{prefix}/screen/upload in batches one
 * request may carry; each batch's references are written into
 * `temporaryFiles`, whose server hook validates them and appends them to
 * `files`. A selection dropped while an upload runs is queued behind it.
 */
const screen = useScreen()

const isDragging = ref(false)
const uploading = ref(false)
const uploadedCount = ref(0)
const totalCount = ref(0)
const uploadError = ref('')
const inputId = `file-upload-${screen.id}`

const uploadChunk = computed<{ files: number; bytes: number }>(() => screen.props.value.uploadChunk ?? { files: 0, bytes: 0 })
const fileRows = computed<{ name: string; size: string }[]>(() => screen.props.value.fileRows ?? [])
const fileErrors = computed(() =>
    Object.entries(screen.errors.value)
        .filter(([key]) => key === 'temporaryFiles' || key.startsWith('temporaryFiles.'))
        .flatMap(([, messages]) => messages),
)
const progressText = computed(() =>
    __('Uploading :done of :total...').replace(':done', String(uploadedCount.value)).replace(':total', String(totalCount.value)),
)

const queue = createUploadQueue<File>({
    maxFiles: uploadChunk.value.files,
    maxBytes: uploadChunk.value.bytes,
    send: async (batch) => {
        try {
            const references = await uploadFiles(batch)
            await screen.set('temporaryFiles', references, { live: true })
        } catch {
            // The server reports a failed upload without detail: one message for every failure.
            throw __('The upload failed. Please try again, or select fewer or smaller files.')
        }
    },
    onChange: (state) => {
        uploading.value = state.uploading
        uploadedCount.value = state.uploadedCount
        totalCount.value = state.totalCount
        uploadError.value = state.error
    },
})

function handleDrop(event: DragEvent): void {
    isDragging.value = false
    const selection = Array.from(event.dataTransfer?.files ?? [])
    void queue.add(screen.state.multiple ? selection : selection.slice(0, 1))
}

function handleSelect(event: Event): void {
    const input = event.target as HTMLInputElement
    void queue.add(Array.from(input.files ?? []))
    input.value = ''
}
</script>

<template>
    <div class="w-full">
        <div
            class="relative rounded-lg border-2 border-dashed border-gray-300 p-6 transition-all duration-200 hover:border-gray-400"
            :class="{ 'border-brand-primary bg-brand-primary/5': isDragging }"
            @dragover.prevent="isDragging = true"
            @dragleave.prevent="isDragging = false"
            @drop.prevent="handleDrop"
        >
            <div class="text-center">
                <svg class="mx-auto h-12 w-12 text-gray-400" stroke="currentColor" fill="none" viewBox="0 0 48 48">
                    <path
                        d="M28 8H12a4 4 0 00-4 4v20m32-12v8m0 0v8a4 4 0 01-4 4H12a4 4 0 01-4-4v-4m32-4l-3.172-3.172a4 4 0 00-5.656 0L28 28M8 32l9.172-9.172a4 4 0 015.656 0L28 28m0 0l4 4m4-24h8m-4-4v8m-12 4h.02"
                        stroke-width="2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </svg>

                <p class="mt-2 text-sm text-gray-600">
                    <label :for="inputId" class="text-brand-primary hover:text-brand-primary/80 relative cursor-pointer rounded-md font-medium">
                        <span>{{ __('Select file') }}</span>
                        <input
                            :id="inputId"
                            type="file"
                            class="sr-only"
                            :accept="screen.props.value.accept"
                            :multiple="screen.state.multiple"
                            @change="handleSelect"
                        />
                    </label>
                    <span class="text-gray-500"> {{ __('or drag & drop') }}</span>
                </p>

                <p class="mt-1 text-xs text-gray-500">
                    <template v-if="screen.props.value.accept">
                        {{ __('Allowed file types:') }} {{ String(screen.props.value.accept).replaceAll('.', '') }}
                    </template>
                    <template v-if="!screen.props.value.unlimited">
                        <br />{{ __('Max. file size:') }} {{ screen.props.value.maxSize }}
                    </template>
                </p>
            </div>

            <div v-if="uploading" class="absolute inset-0 flex items-center justify-center rounded-lg bg-white/90">
                <div class="text-center">
                    <svg class="text-brand-primary mx-auto h-8 w-8 animate-spin" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
                        <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                        <path
                            class="opacity-75"
                            fill="currentColor"
                            d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                        ></path>
                    </svg>
                    <p class="mt-2 text-sm text-gray-600">
                        <span v-if="totalCount <= uploadChunk.files || uploadChunk.files <= 0">{{ __('Uploading...') }}</span>
                        <span v-else>{{ progressText }}</span>
                    </p>
                </div>
            </div>
        </div>

        <div v-if="uploadError" class="mt-2 rounded border border-red-200 bg-red-50 p-3 text-sm text-red-700">
            <span>{{ uploadError }}</span>
        </div>

        <div v-if="fileErrors.length" class="mt-2 text-sm text-red-600">
            {{ fileErrors[0] }}
        </div>

        <div v-if="fileRows.length > 0" class="mt-4 space-y-2">
            <div class="flex items-center justify-between">
                <div class="text-sm font-medium text-gray-700">{{ __('Uploaded files') }} ({{ fileRows.length }})</div>
                <button v-if="fileRows.length > 1" type="button" class="text-xs text-red-600 hover:text-red-500" @click="screen.call('clearFiles')">
                    {{ __('Remove all') }}
                </button>
            </div>
            <ul class="divide-y divide-gray-200 rounded-lg border border-gray-200">
                <li
                    v-for="(file, index) in fileRows"
                    :key="`dropzone-file-${index}-${file.name}`"
                    class="flex items-center justify-between px-4 py-3 hover:bg-gray-50"
                >
                    <div class="flex min-w-0 flex-1 items-center">
                        <svg class="mr-3 h-5 w-5 shrink-0 text-gray-400" fill="currentColor" viewBox="0 0 20 20">
                            <path
                                fill-rule="evenodd"
                                d="M8 4a3 3 0 00-3 3v4a5 5 0 0010 0V7a1 1 0 112 0v4a7 7 0 11-14 0V7a5 5 0 0110 0v4a3 3 0 11-6 0V7a1 1 0 012 0v4a1 1 0 102 0V7a3 3 0 00-3-3z"
                                clip-rule="evenodd"
                            />
                        </svg>
                        <div class="min-w-0 flex-1">
                            <p class="truncate text-sm font-medium text-gray-900">{{ file.name }}</p>
                            <p class="text-xs text-gray-500">{{ file.size }}</p>
                        </div>
                    </div>

                    <button
                        type="button"
                        :aria-label="__('Remove file')"
                        class="ml-4 shrink-0 text-red-600 hover:text-red-500"
                        @click="screen.call('removeFile', index)"
                    >
                        <svg class="h-5 w-5" fill="currentColor" viewBox="0 0 20 20">
                            <path
                                fill-rule="evenodd"
                                d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
                                clip-rule="evenodd"
                            />
                        </svg>
                    </button>
                </li>
            </ul>
        </div>
    </div>
</template>
