<script setup lang="ts">
import { useRelationField } from '../../../composables/useRelationField'
import { __ } from '../../../runtime/i18n'
import Button from '../../../components/ui/Button.vue'
import InputError from '../../../components/ui/InputError.vue'
import InputLabel from '../../../components/ui/InputLabel.vue'
import MagnifyingGlass from '../../../components/ui/icons/MagnifyingGlass.vue'
import XMark from '../../../components/ui/icons/XMark.vue'

/** The relation field of the default theme. */
const { state, label, onInputClick, openPicker, clear } = useRelationField()
</script>

<template>
    <div>
        <InputLabel :for="state.fieldName" :value="label" :required="state.required" :help-text="state.helpText" />
        <div class="flex">
            <input
                class="focus:ring-brand-border block h-8 w-full cursor-pointer appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
                type="text"
                readonly
                :id="state.fieldName"
                :value="state.displayTitle"
                @click="onInputClick"
            />

            <button
                v-if="state.displayTitle && !state.readonly"
                :aria-label="__('Clear selection')"
                class="mt-0! ml-1! inline-flex h-8 items-center px-2 text-zinc-400 hover:text-zinc-600"
                type="button"
                @click="clear"
            >
                <XMark class="h-5 w-5" />
            </button>

            <Button v-if="!state.readonly" :aria-label="__('Search')" class="mt-0! ml-1! h-8 rounded" type="button" @click="openPicker">
                <MagnifyingGlass />
            </Button>
        </div>
        <InputError :messages="state.errorMessages" class="mt-2" />
    </div>
</template>
