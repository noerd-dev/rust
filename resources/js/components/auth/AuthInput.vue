<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { useModel } from '../../composables/useModel'
import InputLabel from '../ui/InputLabel.vue'
import InputError from '../ui/InputError.vue'

/**
 * The default theme's text input bound to a
 * screen property — the auth screens' only field type.
 */
const props = withDefaults(defineProps<{ name: string; label?: string; type?: string; required?: boolean }>(), { label: '', type: 'text', required: false })

const screen = useScreen()
const model = useModel<string>(props.name)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="label" :required="required" />

        <input
            v-model="model"
            autocomplete="off"
            class="focus:ring-brand-border block h-8 w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
            :type="type"
            :id="name"
            :name="name"
        />
        <InputError :messages="screen.errors.value[name] ?? null" class="mt-2" />
    </div>
</template>
