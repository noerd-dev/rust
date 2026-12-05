<script setup lang="ts">
import { XMarkIcon } from '@heroicons/vue/20/solid'
import { clearScreenError, screenError } from '../runtime/errors'
import { __ } from '../runtime/i18n'

/**
 * Tells the person that a request failed (an action the server refused, a
 * lost connection). Rendered once by the layouts; stays until dismissed or
 * the next page.
 */
</script>

<template>
    <div v-if="screenError" role="alert" class="fixed inset-x-0 bottom-4 z-[70] flex justify-center px-4">
        <div class="flex max-w-lg items-start gap-3 rounded-md bg-red-600 px-4 py-3 text-sm text-white shadow-lg">
            <span>{{ screenError }}</span>
            <button type="button" class="-m-1 rounded p-1 hover:bg-white/20 focus:ring-2 focus:ring-white focus:outline-none" @click="clearScreenError">
                <span class="sr-only">{{ __('Dismiss') }}</span>
                <XMarkIcon class="size-4" aria-hidden="true" />
            </button>
        </div>
    </div>
</template>
